#!/usr/bin/env python3
"""An independent reference for the slices in tests/zz_sphincs.rs, written
from FIPS 205 (SLH-DSA-SHA2-128s) with hashlib. It prints the known answers
the Rust test embeds. It is not checked against official test vectors."""
import hashlib

N = 16
WOTS_HASH, WOTS_PK, TREE, FORS_TREE, FORS_ROOTS, WOTS_PRF, FORS_PRF = range(7)

def adrs(layer, tree, kind, keypair, a, b):
    # ADRSc: layer(1) || tree(8) || type(1) || three 4-byte words
    return bytes([layer]) + tree.to_bytes(8, "big") + bytes([kind]) + keypair.to_bytes(4, "big") + a.to_bytes(4, "big") + b.to_bytes(4, "big")

def thash(seed, address, message):
    return hashlib.sha256(seed + bytes(64 - N) + address + message).digest()[:N]

def digits(node):
    out = []
    for byte in node:
        out += [byte >> 4, byte & 15]
    csum = sum(15 - d for d in out)
    csum <<= 4                      # (8 - (len2 * lg_w) % 8) % 8 = 4
    two = csum.to_bytes(2, "big")
    out += [two[0] >> 4, two[0] & 15, two[1] >> 4]
    assert len(out) == 35
    return out

def chain(x, start, steps, seed, layer, tree, keypair, index):
    for j in range(start, start + steps):
        x = thash(seed, adrs(layer, tree, WOTS_HASH, keypair, index, j), x)
    return x

def wots_secret(sk_seed, seed, layer, tree, keypair, index):
    return thash(seed, adrs(layer, tree, WOTS_PRF, keypair, index, 0), sk_seed)

def wots_public(sk_seed, seed, layer, tree, keypair):
    ends = b"".join(chain(wots_secret(sk_seed, seed, layer, tree, keypair, i), 0, 15, seed, layer, tree, keypair, i) for i in range(35))
    return thash(seed, adrs(layer, tree, WOTS_PK, keypair, 0, 0), ends)

def wots_sign(node, sk_seed, seed, layer, tree, keypair):
    return b"".join(chain(wots_secret(sk_seed, seed, layer, tree, keypair, i), 0, d, seed, layer, tree, keypair, i) for i, d in enumerate(digits(node)))

def wots_pk_from_sig(sig, node, seed, layer, tree, keypair):
    ends = b"".join(chain(sig[16 * i:16 * i + 16], d, 15 - d, seed, layer, tree, keypair, i) for i, d in enumerate(digits(node)))
    return thash(seed, adrs(layer, tree, WOTS_PK, keypair, 0, 0), ends)

def levels(leaves, parent):
    rows = [leaves]
    while len(rows[-1]) > 1:
        below = rows[-1]
        rows.append([parent(len(rows), i, below[2 * i], below[2 * i + 1]) for i in range(len(below) // 2)])
    return rows

def path(rows, index):
    return b"".join(rows[k][(index >> k) ^ 1] for k in range(len(rows) - 1))

def root_from_path(leaf, index, auth, parent):
    node = leaf
    for k in range(len(auth) // 16):
        sibling = auth[16 * k:16 * k + 16]
        if (index >> k) & 1 == 0:
            node = parent(k + 1, index >> (k + 1), node, sibling)
        else:
            node = parent(k + 1, index >> (k + 1), sibling, node)
    return node

if __name__ == "__main__":
    seed = bytes(range(0x10, 0x20))
    sk_seed = bytes(range(0xa0, 0xb0))
    node = hashlib.sha256(b"zz_sphincs node").digest()[:16]
    layer, tree, keypair = 3, 0x05a1b2c3, 301

    sig = wots_sign(node, sk_seed, seed, layer, tree, keypair)
    leaf = wots_public(sk_seed, seed, layer, tree, keypair)
    assert wots_pk_from_sig(sig, node, seed, layer, tree, keypair) == leaf
    print("node      ", node.hex())
    print("digits    ", "".join(f"{d:x}" for d in digits(node)))
    print("wots sig  ", hashlib.sha256(sig).hexdigest(), "(sha256 of the 560 bytes)")
    print("wots pk   ", leaf.hex())

    xmss = lambda height, index, left, right: thash(seed, adrs(layer, tree, TREE, 0, height, index), left + right)
    rows = levels([wots_public(sk_seed, seed, layer, tree, k) for k in range(512)], xmss)
    auth = path(rows, keypair)
    assert root_from_path(leaf, keypair, auth, xmss) == rows[-1][0]
    print("xmss root ", rows[-1][0].hex())

    ftree, number, index = 0x2abcdef0123456, 13, 0xabc
    first = number * 4096
    secret = lambda t: thash(seed, adrs(0, ftree, FORS_PRF, keypair, 0, t), sk_seed)
    fors = lambda height, i, left, right: thash(seed, adrs(0, ftree, FORS_TREE, keypair, height, (first >> height) + i), left + right)
    frows = levels([thash(seed, adrs(0, ftree, FORS_TREE, keypair, 0, first + i), secret(first + i)) for i in range(4096)], fors)
    fauth = path(frows, index)
    assert root_from_path(frows[0][index], index, fauth, fors) == frows[-1][0]
    print("fors root ", frows[-1][0].hex())
