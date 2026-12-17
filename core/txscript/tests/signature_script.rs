//! `SignatureScript` holds a signature script of any length up to its own, and is its bytes.

use kaa_core_txscript::SignatureScript;

#[test]
fn a_signature_script_held_in_place_is_its_bytes() {
    // Of every length up to the bytes it is held in, the empty one and the full one included.
    let bytes: Vec<u8> = (1..=8).collect();
    for len in 0..=8 {
        let script = SignatureScript::<8>::new(&bytes[..len]);
        assert_eq!(script[..], bytes[..len]);
        assert_eq!(script.len(), len);
        assert_eq!(script.to_vec(), bytes[..len].to_vec());
    }
    // Two are equal when their bytes are: a shorter one is not the longer one it starts.
    assert_eq!(SignatureScript::<8>::new(&bytes[..3]), SignatureScript::<8>::new(&[1, 2, 3]));
    assert_ne!(SignatureScript::<8>::new(&bytes[..3]), SignatureScript::<8>::new(&bytes[..4]));
    assert_ne!(SignatureScript::<8>::new(&[1, 2, 0]), SignatureScript::<8>::new(&[1, 2]));
}

#[test]
#[should_panic(expected = "a signature script fits the bytes it is held in")]
fn a_signature_script_longer_than_its_place_is_refused() {
    SignatureScript::<8>::new(&[0; 9]);
}
