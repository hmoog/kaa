#!/usr/bin/env python3
"""Writes tests/contracts/zz_sphincs.ag.

The fifteen chain steps are spelled out, because a loop variable costs
script bytes at every step, and Tower repeats the body of Wots: Argent has
no way to share it that does not cost bytes (a function is inlined with a
copy of every argument). So the source is generated.

    python3 gen_contract.py tests/contracts/zz_sphincs.ag
"""
import sys

ZEROS = "byte[48](0x" + "00" * 48 + ")"


def steps(indent):
    return "\n".join(
        f"{indent}if (d <= {j}) {{ x = sha256(byte[](cp + byte[1](0x{j:02x}) + x)).slice(0, 16); }}"
        for j in range(15))


def wots(indent, node, comments=True):
    """The body of one WOTS+ layer. It reads `base`, `keypair`, `chains` and
    the node named `node`, and leaves the compressed public key in `pk`."""
    text = f'''// ... type WOTS_HASH, the key pair, the high bytes of the chain address.
byte[] hp = byte[](base + byte[1](0x00) + keypair + byte[3](0x000000));

// One byte per base-16 digit, the high digit of a byte first.
byte[] digits = byte[]("");
for (k, 0, 16, 16) {{
    int b = int(byte[2](byte[]({node}.slice(k, k + 1) + byte[1](0x00))));
    digits = byte[](digits + ((b / 16) as byte[1]) + ((b % 16) as byte[1]));
}}
// The checksum is 15 * 32 less the digits. Eight digit bytes read as
// one number sum to less than 255, and 256 = 1 mod 255.
int csum = 480 - int(byte[8](digits.slice(0, 8))) % 255 - int(byte[8](digits.slice(8, 16))) % 255
    - int(byte[8](digits.slice(16, 24))) % 255 - int(byte[8](digits.slice(24, 32))) % 255;
digits = byte[](digits + ((csum / 256) as byte[1]) + (((csum / 16) % 16) as byte[1]) + ((csum % 16) as byte[1]));

byte[] ends = byte[]("");
for (i, 0, 35, 35) {{
    int d = int(byte[1](digits.slice(i, i + 1)));
    // The low byte of the chain address and the high bytes of the
    // hash address.
    byte[] cp = byte[](hp + (i as byte[4]));
    byte[] x = chains.slice(16 * i, 16 * i + 16);
    // Step j runs when the chain starts at or before it.
{steps("    ")}
    ends = byte[](ends + x);
}}
// T_len under the WOTS_PK address: type 1, the key pair, eight zero bytes.
byte[] pk = sha256(byte[](base + byte[1](0x01) + keypair + byte[8](0x0000000000000000) + ends)).slice(0, 16);'''
    lines = text.split("\n")
    if not comments:
        lines = [line for line in lines if line.strip() and not line.strip().startswith("//")]
    return "\n".join((indent + line) if line else "" for line in lines)


SRC = '''// Feasibility spike, not a verifier: slices of SLH-DSA-SHA2-128s (FIPS 205)
// signature verification, to measure what they cost in script.
//
// Nothing here is used by the account type. tests/zz_sphincs.rs compiles
// and runs it. Each actor checks one part against the value its state
// holds, and returns its output unchanged.
//
// Every hash is Trunc_16(SHA-256(PK.seed || 48 zero bytes || ADRSc || M))
// with the 22-byte compressed address
//   layer(1) || tree(8) || type(1) || key pair(4) || word(4) || word(4).
//
// This file is generated: see gen_contract.py beside the notes of the spike.

state Pinned {
    byte[16] expected;
}

// What Argent adds around a body that checks nothing.
actor Base owns Pinned {
    entry verify() emits next: Base {
        require(next.value == self.value);
        become next <- self;
    }
}

// One WOTS+ layer: the public key that a signature of 35 chain values
// gives for a 16-byte node, compressed to one value (wots_pkFromSig).
actor Wots owns Pinned {
    entry verify(byte[16] node, byte[] chains, byte[16] seed, byte[1] layer, byte[8] tree, byte[4] keypair) emits next: Wots {
        require(chains.length == 560);
        // What every hash of this layer starts with.
        byte[] base = byte[](seed + ZEROS + layer + tree);
WOTS_OF_NODE
        require(byte[16](pk) == expected);
        require(next.value == self.value);
        become next <- self;
    }
}

// One authentication path of height 9, as each XMSS layer has: the root
// that a leaf at `index` and nine siblings give (the loop of xmss_pkFromSig).
actor Merkle owns Pinned {
    entry verify(byte[16] leaf, byte[] path, int index, byte[16] seed, byte[1] layer, byte[8] tree) emits next: Merkle {
        require(path.length == 144);
        require(index >= 0 && index < 512);
        // ... type TREE, four zero bytes where a key pair would be, and the
        // high bytes of the height.
        byte[] tp = byte[](seed + ZEROS + layer + tree + byte[8](0x0200000000000000));
        byte[] node = byte[](leaf);
        int t = index;
        for (k, 0, 9, 9) {
            // The height and the high bytes of the index, then its low
            // byte: the parent's index is below 256. The node goes left of
            // its sibling when its own index is even: either order is 32
            // bytes of node, sibling, node.
            node = sha256(byte[](tp + ((k + 1) as byte[4]) + ((t / 2) as byte[2]).slice(0, 1)
                + byte[](node + path.slice(16 * k, 16 * k + 16) + node).slice(t % 2 * 16, t % 2 * 16 + 32))).slice(0, 16);
            t = t / 2;
        }
        require(byte[16](node) == expected);
        require(next.value == self.value);
        become next <- self;
    }
}

// One FORS tree of height 12: the root that a secret value at `index` of
// tree `number` and twelve siblings give (one round of fors_pkFromSig).
actor Fors owns Pinned {
    entry verify(byte[16] secret, byte[] path, int index, int number, byte[16] seed, byte[8] tree, byte[4] keypair) emits next: Fors {
        require(path.length == 192);
        require(index >= 0 && index < 4096);
        require(number >= 0 && number < 14);
        // Layer 0, type FORS_TREE, the key pair, the high bytes of the height.
        byte[] fp = byte[](seed + ZEROS + byte[1](0x00) + tree + byte[1](0x03) + keypair + byte[3](0x000000));
        // The leaf's index among the leaves of all trees. It is below 2^16.
        // 65537 times it is its two bytes twice, low byte first: bytes 1
        // and 2 of that are the index with its high byte first.
        int t = number * 4096 + index;
        byte[] node = sha256(byte[](fp + byte[3](0x000000) + ((t * 65537) as byte[5]).slice(1, 3) + secret)).slice(0, 16);
        for (j, 0, 12, 12) {
            // The height, the high bytes of the index, its two low bytes,
            // and the node on the side its own index says.
            node = sha256(byte[](fp + ((j + 1) as byte[3]) + ((t / 2 * 65537) as byte[5]).slice(1, 3)
                + byte[](node + path.slice(16 * j, 16 * j + 16) + node).slice(t % 2 * 16, t % 2 * 16 + 32))).slice(0, 16);
            t = t / 2;
        }
        require(byte[16](node) == expected);
        require(next.value == self.value);
        become next <- self;
    }
}

// Not a part of the scheme as it stands: seven WOTS+ layers in one script,
// each signing the public key of the one before it, at layers 0 to 6 of
// one tree address and key pair. The real hypertree has a Merkle path
// between two layers and another address for each. This is here to see
// what the compiler and the engine do with a script of the size a whole
// verifier needs. The body of a layer is that of Wots.
actor Tower owns Pinned {
    entry verify(byte[16] node, byte[] signatures, byte[16] seed, byte[8] tree, byte[4] keypair) emits next: Tower {
        require(signatures.length == 3920);
        byte[] padded = byte[](seed + ZEROS);
        byte[] top = byte[](node);
        for (l, 0, 7, 7) {
            byte[] chains = signatures.slice(560 * l, 560 * l + 560);
            byte[] base = byte[](padded + (l as byte[1]) + tree);
WOTS_OF_TOP
            top = pk;
        }
        require(byte[16](top) == expected);
        require(next.value == self.value);
        become next <- self;
    }
}

app ZzSphincs {
    actor Base;
    actor Wots;
    actor Merkle;
    actor Fors;
    actor Tower;
}
'''

out = (SRC.replace("ZEROS", ZEROS)
       .replace("WOTS_OF_NODE", wots(" " * 8, "node"))
       .replace("WOTS_OF_TOP", wots(" " * 12, "top", comments=False)))
open(sys.argv[1], "w").write(out)
