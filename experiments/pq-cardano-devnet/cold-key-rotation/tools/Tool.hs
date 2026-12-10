{-# LANGUAGE DataKinds #-}
{-# LANGUAGE OverloadedStrings #-}
{-# LANGUAGE TypeApplications #-}

module Main (main) where

import Cardano.Api hiding (ConwayEra)
import Cardano.Api.Experimental.Certificate (OperationalCertificate (..))
import qualified Cardano.Crypto.DSIGN as D
import Cardano.Crypto.Seed (readSeedFromSystemEntropy, mkSeedFromBytes, getSeedBytes)
import Cardano.Crypto.Util (getSignableRepresentation)
import qualified Cardano.Crypto.Hash as H
import Cardano.Ledger.Alonzo.TxWits (coldAlonzoTxWitsL)
import Cardano.Ledger.Hashes (hashAnnotated, extractHash, EraIndependentTxBody)
import qualified Data.Set as Set
import Lens.Micro ((^.), (&), (%~))
import Cardano.Crypto.Init (cryptoInit)
import Cardano.Ledger.BaseTypes (natVersion)
import Cardano.Ledger.Binary (decodeFull', serialize', decodeFullAnnotator, decCBOR, FixedSizeCodec (..))
import Cardano.Ledger.Conway (ConwayEra)
import Cardano.Ledger.Conway.TxCert (ConwayTxCert (..))
import qualified Cardano.Ledger.Core as L
import qualified Cardano.Ledger.Keys as L
import Cardano.Ledger.State (ColdKeyRotation (..), ColdScheme (..), ColdWitness (..), coldKeyHash)
import System.Posix.Files (setFileMode)
import Cardano.Protocol.TPraos.OCert (OCert (..), OCertSignable (..), KESPeriod (..))
import qualified Data.Aeson as Aeson
import qualified Data.Aeson.KeyMap as KM
import qualified Data.ByteString as BS
import qualified Data.ByteString.Base16 as Base16
import qualified Data.ByteString.Lazy as LBS
import qualified Data.Text.Encoding as Text
import Data.Word (Word64)
import System.Environment (getArgs)
import Text.Read (readEither)

main :: IO ()
main = do
  cryptoInit
  args <- getArgs
  case args of
    ["rotation-certificate", input, newKeyFile, generationArg, output] -> do
      generation <- number generationArg
      pq <- isMLKey newKeyFile
      (scheme, keyHash) <- if pq
        then do key <- readRawEnvelope newKeyFile
                if BS.length key /= 1312 then fail "Expected an ML-DSA-44 verification key" else pure ()
                pure (ColdMLDSA44, coldKeyHash key)
        else do StakePoolVerificationKey newKey <- readEnvelope newKeyFile
                pure (ColdEd25519, L.hashKey newKey)
      envelope <- BS.readFile input >>= either fail pure . Aeson.eitherDecodeStrict'
      case envelope of
        Aeson.Object fields | Just (Aeson.String hex) <- KM.lookup "cborHex" fields -> do
          bytes <- either fail pure (Base16.decode (Text.encodeUtf8 hex))
          certificate <- either (fail . show) pure (decodeFull' (natVersion @9) bytes)
          case certificate :: ConwayTxCert ConwayEra of
            ConwayTxCertPool (L.RegPool params) -> do
              let rotated = ConwayTxCertPool (L.RegPoolWithRotation params
                    (ColdKeyRotation generation scheme keyHash)) :: ConwayTxCert ConwayEra
                  encoded = Text.decodeUtf8 (Base16.encode (serialize' (natVersion @9) rotated))
              LBS.writeFile output (Aeson.encode (Aeson.Object (KM.insert "cborHex" (Aeson.String encoded) fields)))
            _ -> fail "Expected an ordinary pool registration certificate"
        _ -> fail "Expected a certificate text envelope"
    ["issue-opcert", coldFile, identityFile, hotFile, generationArg, counterArg, periodArg, output] -> do
      generation <- number generationArg
      if generation == 0 then fail "Use cardano-cli for generation-zero certificates" else pure ()
      counter <- number counterArg
      period <- either fail pure (readEither periodArg :: Either String Word)
      StakePoolVerificationKey identity <- readEnvelope identityFile
      KesVerificationKey hot <- readEnvelope hotFile
      let poolId = L.hashKey identity
      pq <- isMLKey coldFile
      certificate <- if pq
        then do
          cold <- readMLSigningKey coldFile
          let msg = getSignableRepresentation (OCertSignableForScheme ColdMLDSA44 poolId generation hot counter (KESPeriod period) :: OCertSignable StandardCrypto)
              witness = makeWitness cold msg
          pure $ OperationalCertificate (OCertMLDSA44 hot counter (KESPeriod period) witness) (StakePoolVerificationKey identity)
        else do
          StakePoolSigningKey cold <- readEnvelope coldFile
          let signature = L.signedDSIGN cold (OCertSignableForPool poolId generation hot counter (KESPeriod period))
          pure $ OperationalCertificate (OCert hot counter (KESPeriod period) signature)
            (getVerificationKey (StakePoolSigningKey cold))
      writeFileTextEnvelope (File output) Nothing certificate >>= either (fail . show) pure
    ["key-gen-mldsa", signingFile, verificationFile] -> do
      seed <- readSeedFromSystemEntropy 32
      let key = D.genKeyDSIGN @D.MLDSA44DSIGN seed
      writeRawEnvelope "PoolColdSigningKey_MLDSA44" signingFile (getSeedBytes seed)
      setFileMode signingFile 0o600
      writeRawEnvelope "PoolColdVerificationKey_MLDSA44" verificationFile (rawEncodeFixedSized (D.deriveVerKeyDSIGN key))
    ["sign-cold-tx", input, signingFile, output] -> do
      cold <- readMLSigningKey signingFile
      fields <- readEnvelopeFields input
      bytes <- envelopeBytes fields
      tx <- either (fail . show) pure $ decodeFullAnnotator (natVersion @9) "mixed cold tx" decCBOR (LBS.fromStrict bytes)
      let body = (tx :: L.Tx L.TopTx ConwayEra) ^. L.bodyTxL
          witness = makeWitness cold (H.hashToBytes $ extractHash $ hashAnnotated @_ @EraIndependentTxBody body)
          signed = tx & L.witsTxL . coldAlonzoTxWitsL %~ Set.insert witness
      writeEnvelopeFields output fields (serialize' (natVersion @9) signed)
    _ -> fail $ unlines
      [ "key-gen-mldsa SIGNING_KEY VERIFICATION_KEY"
      , "sign-cold-tx INPUT_SIGNED_TX MLDSA_SIGNING_KEY OUTPUT_SIGNED_TX"
      , "rotation-certificate INPUT_CERT NEW_COLD_VKEY CURRENT_GENERATION OUTPUT_CERT"
      , "issue-opcert NEW_COLD_SKEY ORIGINAL_POOL_VKEY KES_VKEY NEW_GENERATION COUNTER KES_PERIOD OUTPUT_CERT"
      ]
  where
    number :: String -> IO Word64
    number = either fail pure . readEither

readEnvelope :: HasTextEnvelope a => FilePath -> IO a
readEnvelope path = readFileTextEnvelope (File path) >>= either (fail . show) pure

readEnvelopeFields :: FilePath -> IO (KM.KeyMap Aeson.Value)
readEnvelopeFields file = do
  value <- BS.readFile file >>= either fail pure . Aeson.eitherDecodeStrict'
  case value of
    Aeson.Object fields -> pure fields
    _ -> fail "Expected text envelope"

envelopeBytes :: KM.KeyMap Aeson.Value -> IO BS.ByteString
envelopeBytes fields = case KM.lookup "cborHex" fields of
  Just (Aeson.String hex) -> either fail pure $ Base16.decode (Text.encodeUtf8 hex)
  _ -> fail "Missing cborHex"

writeEnvelopeFields :: FilePath -> KM.KeyMap Aeson.Value -> BS.ByteString -> IO ()
writeEnvelopeFields file fields bytes = LBS.writeFile file $ Aeson.encode $ Aeson.Object $
  KM.insert "cborHex" (Aeson.String (Text.decodeUtf8 (Base16.encode bytes))) fields

isMLKey :: FilePath -> IO Bool
isMLKey file = do
  fields <- readEnvelopeFields file
  pure $ KM.lookup "type" fields `elem`
    [Just (Aeson.String "PoolColdSigningKey_MLDSA44"), Just (Aeson.String "PoolColdVerificationKey_MLDSA44")]

readRawEnvelope :: FilePath -> IO BS.ByteString
readRawEnvelope file = readEnvelopeFields file >>= envelopeBytes >>= either (fail . show) pure . decodeFull' (natVersion @9)

writeRawEnvelope :: Aeson.Value -> FilePath -> BS.ByteString -> IO ()
writeRawEnvelope typ file bytes = writeEnvelopeFields file (KM.fromList [("type", typ), ("description", "Experimental pool cold key")]) (serialize' (natVersion @9) bytes)

readMLSigningKey :: FilePath -> IO (D.SignKeyDSIGN D.MLDSA44DSIGN)
readMLSigningKey file = do
  fields <- readEnvelopeFields file
  if KM.lookup "type" fields /= Just (Aeson.String "PoolColdSigningKey_MLDSA44") then fail "Expected ML-DSA signing key" else pure ()
  seed <- readRawEnvelope file
  if BS.length seed /= 32 then fail "Invalid ML-DSA seed length" else pure $ D.genKeyDSIGN (mkSeedFromBytes seed)

makeWitness :: D.SignKeyDSIGN D.MLDSA44DSIGN -> BS.ByteString -> ColdWitness
makeWitness key message = ColdWitness (rawEncodeFixedSized $ D.deriveVerKeyDSIGN key) (rawEncodeFixedSized $ D.signDSIGN () message key)
