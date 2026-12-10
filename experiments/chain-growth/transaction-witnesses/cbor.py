"""Minimal CBOR decoder that keeps the byte span of every item.

Used by witness_anatomy.py to measure how many bytes of a transaction each
component occupies. Sizes are taken from the spans of the original bytes,
never from re-encoding, so they are exactly what went on chain.

decode(buf, pos) returns an Item: kind, value, start, end.
  kind    "uint" "nint" "bytes" "text" "array" "map" "tag" "simple" "float"
  value   int | bytes | str | [Item] | [(Item, Item)] | (tag, Item) | ...
Indefinite-length strings, arrays and maps are supported (pre-Alonzo
wallets emitted them). Tags are kept as wrappers; untag() strips them,
which is how the Conway tag-258 set and tag-259 aux-data wrappers are
handled.

Run:  python transaction-witnesses/cbor.py --self-test
"""

import struct
import sys


class Item:
    __slots__ = ("kind", "value", "start", "end")

    def __init__(self, kind, value, start, end):
        self.kind, self.value, self.start, self.end = kind, value, start, end

    @property
    def size(self):
        return self.end - self.start

    def __repr__(self):
        return f"Item({self.kind}, {self.value!r}, {self.start}:{self.end})"


class CborError(ValueError):
    pass


_BREAK = object()


def _head(buf, pos):
    """Read the initial byte and its argument. Returns (major, info, arg, pos)."""
    if pos >= len(buf):
        raise CborError(f"truncated at {pos}")
    b = buf[pos]
    major, info = b >> 5, b & 0x1F
    pos += 1
    if info < 24:
        return major, info, info, pos
    if info == 24:
        n = 1
    elif info == 25:
        n = 2
    elif info == 26:
        n = 4
    elif info == 27:
        n = 8
    elif info == 31:
        return major, info, None, pos  # indefinite length or break
    else:
        raise CborError(f"reserved additional info {info} at {pos - 1}")
    if pos + n > len(buf):
        raise CborError(f"truncated argument at {pos}")
    return major, info, int.from_bytes(buf[pos:pos + n], "big"), pos + n


def decode(buf, pos=0):
    item = _decode(buf, pos)
    if item is _BREAK:
        raise CborError(f"unexpected break at {pos}")
    return item


def _decode(buf, pos):
    start = pos
    major, info, arg, pos = _head(buf, pos)
    if major == 0:
        return Item("uint", arg, start, pos)
    if major == 1:
        return Item("nint", -1 - arg, start, pos)
    if major in (2, 3):
        kind = "bytes" if major == 2 else "text"
        if arg is None:  # indefinite: chunks until break
            chunks = []
            while True:
                if pos < len(buf) and buf[pos] == 0xFF:
                    pos += 1
                    break
                chunk = _decode(buf, pos)
                if chunk is _BREAK or chunk.kind != kind:
                    raise CborError(f"bad chunk in indefinite string at {pos}")
                chunks.append(chunk.value if kind == "bytes" else chunk.value.encode())
                pos = chunk.end
            raw = b"".join(chunks)
        else:
            if pos + arg > len(buf):
                raise CborError(f"truncated string at {pos}")
            raw = bytes(buf[pos:pos + arg])
            pos += arg
        return Item(kind, raw if kind == "bytes" else raw.decode("utf-8", "replace"), start, pos)
    if major == 4:
        items = []
        if arg is None:
            while True:
                it = _decode(buf, pos)
                if it is _BREAK:
                    pos += 1
                    break
                items.append(it)
                pos = it.end
        else:
            for _ in range(arg):
                it = _decode(buf, pos)
                if it is _BREAK:
                    raise CborError(f"break inside definite array at {pos}")
                items.append(it)
                pos = it.end
        return Item("array", items, start, pos)
    if major == 5:
        pairs = []

        def read_pair(p):
            k = _decode(buf, p)
            if k is _BREAK:
                return None, p + 1
            v = _decode(buf, k.end)
            if v is _BREAK:
                raise CborError(f"break in place of map value at {k.end}")
            return (k, v), v.end

        if arg is None:
            while True:
                pair, pos = read_pair(pos)
                if pair is None:
                    break
                pairs.append(pair)
        else:
            for _ in range(arg):
                pair, pos = read_pair(pos)
                if pair is None:
                    raise CborError(f"break inside definite map at {pos}")
                pairs.append(pair)
        return Item("map", pairs, start, pos)
    if major == 6:
        if arg is None:
            raise CborError(f"indefinite tag at {start}")
        inner = _decode(buf, pos)
        if inner is _BREAK:
            raise CborError(f"break after tag at {pos}")
        return Item("tag", (arg, inner), start, inner.end)
    # major 7
    if info == 31:
        return _BREAK
    if info < 24 or info == 24:
        return Item("simple", arg, start, pos)
    if info == 25:
        return Item("float", _half(buf[pos - 2:pos]), start, pos)
    if info == 26:
        return Item("float", struct.unpack(">f", buf[pos - 4:pos])[0], start, pos)
    return Item("float", struct.unpack(">d", buf[pos - 8:pos])[0], start, pos)


def _half(b):
    h = int.from_bytes(b, "big")
    sign = -1.0 if h & 0x8000 else 1.0
    exp, frac = (h >> 10) & 0x1F, h & 0x3FF
    if exp == 0:
        return sign * frac * 2.0 ** -24
    if exp == 31:
        return sign * (float("inf") if frac == 0 else float("nan"))
    return sign * (1 + frac / 1024.0) * 2.0 ** (exp - 15)


def untag(item):
    """Strip any number of tag wrappers (258 sets, 259 aux data, ...)."""
    while item is not None and item.kind == "tag":
        item = item.value[1]
    return item


def map_get(item, key):
    """Value for an integer key of a (possibly tagged) map, or None."""
    m = untag(item)
    if m is None or m.kind != "map":
        return None
    for k, v in m.value:
        if k.kind == "uint" and k.value == key:
            return v
    return None


def count(item):
    """Number of elements of a (possibly tagged) array or map; 0 for None."""
    c = untag(item)
    if c is None:
        return 0
    if c.kind in ("array", "map"):
        return len(c.value)
    return 1


def is_null(item):
    return item is None or (item.kind == "simple" and item.value == 22)


# --- tiny encoder, for tests only -------------------------------------------

def enc_head(major, n):
    if n < 24:
        return bytes([(major << 5) | n])
    for info, size in ((24, 1), (25, 2), (26, 4), (27, 8)):
        if n < 1 << (8 * size):
            return bytes([(major << 5) | info]) + n.to_bytes(size, "big")
    raise ValueError(n)


def enc(v):
    """Encode int, bytes, str, list, dict, bool, None, and (tag, value) tuples."""
    if v is None:
        return b"\xf6"
    if v is True:
        return b"\xf5"
    if v is False:
        return b"\xf4"
    if isinstance(v, int):
        return enc_head(0, v) if v >= 0 else enc_head(1, -1 - v)
    if isinstance(v, bytes):
        return enc_head(2, len(v)) + v
    if isinstance(v, str):
        b = v.encode()
        return enc_head(3, len(b)) + b
    if isinstance(v, list):
        return enc_head(4, len(v)) + b"".join(enc(x) for x in v)
    if isinstance(v, dict):
        return enc_head(5, len(v)) + b"".join(enc(k) + enc(x) for k, x in v.items())
    if isinstance(v, tuple) and len(v) == 2 and isinstance(v[0], int):
        return enc_head(6, v[0]) + enc(v[1])
    raise TypeError(type(v))


def self_test():
    # scalars and spans
    it = decode(enc(1_000_000))
    assert it.kind == "uint" and it.value == 1_000_000 and it.size == 5
    assert decode(enc(-500)).value == -500
    assert decode(enc(b"abc")).value == b"abc"
    assert decode(enc("hé")).value == "hé"
    assert decode(b"\xf5").value == 21 and is_null(decode(b"\xf6"))
    assert decode(b"\xf9\x3c\x00").value == 1.0
    # nested array with spans
    buf = enc([1, [2, 3], b"xy"])
    it = decode(buf)
    assert it.size == len(buf) and [x.kind for x in it.value] == ["uint", "array", "bytes"]
    assert it.value[1].start == 2 and it.value[1].end == 5
    # indefinite array, map and byte string
    ind = b"\x9f\x01\x02\xff"
    assert [x.value for x in decode(ind).value] == [1, 2] and decode(ind).size == 4
    indmap = b"\xbf\x00\x01\x01\x02\xff"
    assert map_get(decode(indmap), 1).value == 2 and count(decode(indmap)) == 2
    indbytes = b"\x5f\x42ab\x41c\xff"
    assert decode(indbytes).value == b"abc" and decode(indbytes).size == len(indbytes)
    # tags: 258 set, 259 aux map, 24 wrapped cbor
    setbuf = enc((258, [b"a", b"b"]))
    assert decode(setbuf).kind == "tag" and count(decode(setbuf)) == 2
    aux = decode(enc((259, {0: {674: ["msg"]}, 1: []})))
    assert map_get(aux, 1).kind == "array" and map_get(aux, 7) is None
    # errors
    for bad in (b"\x18", b"\x82\x01", b"\xff", b"\x9f\x01"):
        try:
            decode(bad)
        except CborError:
            pass
        else:
            raise AssertionError(f"accepted {bad!r}")
    print("self-test ok")


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        self_test()
    else:
        print(__doc__)
