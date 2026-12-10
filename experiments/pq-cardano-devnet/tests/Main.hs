{-# LANGUAGE DataKinds #-}
{-# LANGUAGE NamedFieldPuns #-}
{-# LANGUAGE OverloadedStrings #-}
{-# LANGUAGE TypeApplications #-}
{-# LANGUAGE TypeFamilies #-}

module Main (main) where

import qualified Cardano.Crypto.DSIGN as DSIGN
import qualified Cardano.Crypto.Hash as Hash
import Cardano.Crypto.Init (cryptoInit)
import qualified Cardano.Crypto.KES as KES
import Cardano.Crypto.Seed (mkSeedFromBytes)
import qualified Cardano.Crypto.VRF as VRF
import Cardano.Ledger.BaseTypes (
    Nonce (..),
    ProtVer (..),
    StrictMaybe (..),
    boundRational,
    mkActiveSlotCoeff,
    natVersion,
 )
import Cardano.Ledger.BaseTypes.NonZero (knownNonZeroBounded)
import Cardano.Ledger.Binary (decCBOR, decodeFullAnnotator, serialize')
import Cardano.Ledger.Coin (knownNonZeroCoin)
import Cardano.Ledger.Keys (DSIGN, VKey (..), hashKey, signedDSIGN)
import qualified Cardano.Ledger.State as SL
import Cardano.Protocol.Crypto (KES, StandardCrypto)
import Cardano.Protocol.Praos.BlockHeader
import Cardano.Protocol.Praos.VRF (mkInputVRF)
import Cardano.Protocol.TPraos.BlockHeader (PrevHash (..))
import Cardano.Protocol.TPraos.OCert (KESPeriod (..), OCert (..), OCertSignable (..))
import Cardano.Slotting.EpochInfo (fixedEpochInfo)
import Cardano.Slotting.Slot (EpochSize (..), SlotNo (..), WithOrigin (..))
import Cardano.Slotting.Time (mkSlotLength)
import qualified Codec.Serialise as CBOR
import Control.Monad (unless)
import Control.Monad.Except (runExcept)
import qualified Data.ByteString as BS
import qualified Data.ByteString.Lazy as LBS
import Data.Either (isLeft, isRight)
import qualified Data.Map.Strict as Map
import Data.Maybe (fromJust)
import Ouroboros.Consensus.Config.SecurityParam (SecurityParam (..))
import Ouroboros.Consensus.Protocol.Abstract (ConsensusProtocol (..))
import Ouroboros.Consensus.Protocol.Praos
import Ouroboros.Consensus.Protocol.Praos.Common (MaxMajorProtVer (..))
import Ouroboros.Consensus.Protocol.Praos.Views (PraosLedgerView (..))
import Ouroboros.Consensus.Shelley.Protocol.Abstract (
    ProtocolHeaderSupportsKES (..),
    ProtocolHeaderSupportsProtocol (..),
 )
import Ouroboros.Consensus.Shelley.Protocol.Praos ()

-- Exercise the same StandardCrypto and protocol entry points as the node.
-- Build with the node's project so all CPP selections agree.
main :: IO ()
main = do
    cryptoInit
    let cold = DSIGN.genKeyDSIGN @DSIGN $ seed 1
        coldKey = VKey $ DSIGN.deriveVerKeyDSIGN cold
        issuer = hashKey coldKey
        hot = KES.unsoundPureGenKeyKES @(KES StandardCrypto) $ seed 2
        replacement = KES.unsoundPureGenKeyKES @(KES StandardCrypto) $ seed 3
        cert key n start =
            let vk = KES.unsoundPureDeriveVerKeyKES key
             in OCert vk n start (signedDSIGN cold $ OCertSignable vk n start)
        oc = cert hot 0 (KESPeriod 10)
        vrf = VRF.genKeyVRF $ seed 4
        body =
            HeaderBody
                { hbBlockNo = 1
                , hbSlotNo = SlotNo 100
                , hbPrev = GenesisHash
                , hbIssuer = issuer
                , hbVrfVk = VRF.deriveVerKeyVRF vrf
                , hbVrfRes = VRF.evalCertified () (mkInputVRF (SlotNo 100) NeutralNonce) vrf
                , hbBodySize = 0
                , hbBodyHash = Hash.castHash (Hash.hashWith id BS.empty)
                , hbOCert = mkHeaderOCert coldKey oc
                , hbProtVer = ProtVer (natVersion @9) 0
                }
        sign key period b = Header b (KES.SignedKES $ KES.unsoundPureSignKES () period b key)
        first = sign hot 0 body
        omit b = b{hbOCert = (hbOCert b){hocAuth = SNothing}}
        ordinaryBody = omit body{hbBlockNo = 2, hbSlotNo = SlotNo 101}
        ordinary = sign hot 0 ordinaryBody
        check st hdr =
            runExcept $
                doValidateKESSignature
                    2
                    10
                    Map.empty
                    (praosStateOCertCounters st)
                    (praosStateOCerts st)
                    (protocolHeaderView @(Praos StandardCrypto) hdr)
        initial =
            PraosState
                Origin
                (Map.singleton issuer 0)
                Map.empty
                NeutralNonce
                NeutralNonce
                NeutralNonce
                NeutralNonce
                NeutralNonce
                NeutralNonce
        lv = PraosLedgerView (SL.PoolDistr Map.empty (knownNonZeroCoin @1)) 9000 90112 (ProtVer (natVersion @9) 0)
        cfg =
            PraosConfig
                ( PraosParams
                    10
                    (mkActiveSlotCoeff $ fromJust $ boundRational 1)
                    (SecurityParam $ knownNonZeroBounded @10)
                    2
                    (MaxMajorProtVer $ natVersion @9)
                    10
                )
                (fixedEpochInfo (EpochSize 1000) (mkSlotLength 1))
        apply st hdr =
            reupdateChainDepState @(Praos StandardCrypto)
                cfg
                (protocolHeaderView @(Praos StandardCrypto) hdr)
                (hbSlotNo $ headerBody hdr)
                (TickedPraosState st lv)
        remembered = apply initial first
        integrity = verifyHeaderIntegrity @(Praos StandardCrypto) 10
        rotatedBody = body{hbBlockNo = 3, hbOCert = mkHeaderOCert coldKey (cert replacement 1 (KESPeriod 10))}
        rotated = sign replacement 0 rotatedBody
        afterRotation = apply remembered rotated
        rotatedOrdinary = sign replacement 0 (omit rotatedBody)
        roundtrip hdr =
            decodeFullAnnotator @(Header StandardCrypto)
                (natVersion @9)
                "Header"
                decCBOR
                (LBS.fromStrict $ serialize' (natVersion @9) hdr)
                == Right hdr
    assert "authenticated header validates" $ isRight $ check initial first
    assert "authenticated header integrity" $ integrity first
    assert "certificate-less authentication validates from state" $ isRight $ check remembered ordinary
    assert "ordinary header integrity still verifies KES" $ integrity ordinary
    assert "header codec round trips with and without authentication" $ roundtrip first && roundtrip ordinary
    assert "ordinary header omits cold authentication bytes" $ headerSize ordinary < headerSize first
    assert "missing remembered certificate is rejected" $ isLeft $ check initial ordinary
    let tampered = Header ordinaryBody{hbBlockNo = 99} (headerSig ordinary)
    assert "integrity rejects tampered ordinary header" $ not $ integrity tampered
    assert "full validation rejects tampered ordinary header" $ isLeft $ check remembered tampered
    let forgedHotBody = ordinaryBody{hbOCert = (hbOCert ordinaryBody){hocHotKey = KES.unsoundPureDeriveVerKeyKES replacement}}
        forgedHot = sign replacement 0 forgedHotBody
    assert "self-signed hot-key substitution passes integrity" $ integrity forgedHot
    assert "authenticated state rejects hot-key substitution" $ isStoredMismatch $ check remembered forgedHot
    let forgedStartBody = ordinaryBody{hbSlotNo = SlotNo 110, hbOCert = (hbOCert ordinaryBody){hocStartPeriod = KESPeriod 11}}
        forgedStart = sign hot 0 forgedStartBody
    assert "self-signed start-period substitution passes integrity" $ integrity forgedStart
    assert "authenticated state rejects start-period substitution" $ isStoredMismatch $ check remembered forgedStart
    let forgedCounter = sign hot 0 ordinaryBody{hbOCert = (hbOCert ordinaryBody){hocIssueNo = 1}}
    assert "counter substitution is rejected" $ isCounterMismatch $ check remembered forgedCounter
    let otherCold = DSIGN.genKeyDSIGN @DSIGN $ seed 5
        badAuth = OCertAuth coldKey (signedDSIGN otherCold $ OCertSignable (ocertVkHot oc) 0 (KESPeriod 10))
        badCold = sign hot 0 body{hbOCert = (hbOCert body){hocAuth = SJust badAuth}}
        badIssuer = sign hot 0 body{hbIssuer = hashKey (VKey $ DSIGN.deriveVerKeyDSIGN otherCold)}
    assert "invalid cold signature is rejected" $ isColdFailure $ check initial badCold
    assert "cold-key hash mismatch is rejected" $ isIssuerMismatch $ check initial badIssuer
    assert "rotation authenticates replacement" $ isRight $ check remembered rotated
    assert "replacement works without cold authentication" $ isRight $ check afterRotation rotatedOrdinary
    assert "superseded certificate is rejected" $ isLeft $ check afterRotation ordinary
    assert "rollback restores previous certificate" $ isRight (check remembered ordinary) && isLeft (check remembered rotatedOrdinary)
    let overCounter = sign replacement 0 body{hbOCert = mkHeaderOCert coldKey (cert replacement 2 (KESPeriod 10))}
    assert "counter cannot skip an issue" $ isOverCounter $ check remembered overCounter
    let before = sign hot 0 ordinaryBody{hbSlotNo = SlotNo 99}
        expired = sign hot 0 ordinaryBody{hbSlotNo = SlotNo 120}
        hot1 = fromJust $ KES.unsoundPureUpdateKES () hot 0
        lastPeriod = sign hot1 1 ordinaryBody{hbSlotNo = SlotNo 119}
    assert "before start is rejected" $ isBefore $ check remembered before
    assert "last allowed period validates" $ isRight $ check remembered lastPeriod
    assert "exact expiry is rejected" $ isExpired $ check remembered expired
    let restored = CBOR.deserialiseOrFail (CBOR.serialise afterRotation)
    assert "state codec preserves certificate map" $ restored == Right afterRotation
    assert "restored state validates ordinary header" $ either (const False) (isRight . (`check` rotatedOrdinary)) restored
    putStrLn $ "Header sizes: authenticated=" ++ show (headerSize first) ++ ", ordinary=" ++ show (headerSize ordinary)
  where
    seed n = mkSeedFromBytes $ BS.replicate 32 n
    assert label ok = do
        unless ok $ fail label
        putStrLn $ "PASS " ++ label
    isStoredMismatch (Left StoredOCertMismatch{}) = True
    isStoredMismatch _ = False
    isCounterMismatch (Left IssueNoMismatchOCERT{}) = True
    isCounterMismatch _ = False
    isColdFailure (Left InvalidSignatureOCERT{}) = True
    isColdFailure _ = False
    isIssuerMismatch (Left IssuerKeyMismatchOCERT{}) = True
    isIssuerMismatch _ = False
    isOverCounter (Left CounterOverIncrementedOCERT{}) = True
    isOverCounter _ = False
    isBefore (Left KESBeforeStartOCERT{}) = True
    isBefore _ = False
    isExpired (Left KESAfterEndOCERT{}) = True
    isExpired _ = False
