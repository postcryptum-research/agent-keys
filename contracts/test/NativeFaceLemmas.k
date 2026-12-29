// Lemmas for the proofs of contracts/test/NativeFaceProof.t.sol under Kontrol
// (issue #568). The Kontrol workflow builds that harness with one of the two
// modules below (.github/workflows/kontrol.yml says which proof gets which);
// FACE-OFFSETS serves two proofs of contracts/test/P256SignerProof.t.sol too
// (issue #663), and no other harness is built with this file's rules. What
// each rule is for, and what was run with and without it, is in
// docs/FUZZING.md.
requires "foundry.md"

// A theorem, for every proof of the harness that Kontrol runs.
module FACE-BUFFER
    imports FOUNDRY
    imports INT-SYMBOLIC

    // A buffer of W bytes that holds X equals a constant of W bytes exactly
    // when X is that constant's number. KEVM ships it for W = 32
    // (buf-as-int). The policy packs two 16-byte counts into one slot, and
    // without the narrower form a branch "the count's bytes are zero" stays
    // open beside "the count is not zero": a proof then fails on a path no
    // execution takes.
    rule [buf-as-int-narrow]: B:Bytes ==K #buf(W:Int, X:Int) => X ==Int #asInteger(B)
      requires lengthBytes(B) ==Int W andBool 0 <Int W andBool W <Int 32
       andBool 0 <=Int X andBool X <Int 2 ^Int (8 *Int W)
      [simplification, concrete(B, W), comm]

    rule [buf-as-int-narrow-ml]:
      { B:Bytes #Equals #buf(W:Int, X:Int) } => { X #Equals #asInteger(B) }
      requires lengthBytes(B) ==Int W andBool 0 <Int W andBool W <Int 32
       andBool 0 <=Int X andBool X <Int 2 ^Int (8 *Int W)
      [simplification, concrete(B, W), comm]
endmodule

// The theorem and AN ASSUMPTION, for the two proofs that do not close
// without it.
module FACE-OFFSETS
    imports FACE-BUFFER

    // Not a theorem: a storage location a small offset past one hash is not
    // another hash, nor another hash's location at a different small offset.
    // Solidity's layout of mappings and structs rests on the same: a
    // struct's fields sit at keccak(..) + 0, 1, 2.. and no other mapping's
    // entry is taken to fall there. Kontrol ships its neighbours (a hash is
    // no given constant, two hashes of different data differ) and not this.
    // Without it a read of a registration's second word stays undecided
    // against a write to another mapping's entry.
    rule [keccak-offset-neq-l]:  keccak(_A) +Int N ==Int keccak(_B)        => false requires 0 <Int N andBool N <Int 32 [concrete(N), simplification]
    rule [keccak-offset-neq-r]:  keccak(_A)        ==Int keccak(_B) +Int N => false requires 0 <Int N andBool N <Int 32 [concrete(N), simplification]
    rule [keccak-offset-neq-lr]: keccak(_A) +Int N ==Int keccak(_B) +Int M => false requires 0 <Int N andBool N <Int 32 andBool 0 <Int M andBool M <Int 32 andBool N =/=Int M [concrete(N, M), simplification]
    rule [keccak-offset-neq-ml-l]: { keccak(_A) +Int N #Equals keccak(_B)        } => #Bottom requires 0 <Int N andBool N <Int 32 [concrete(N), simplification]
    rule [keccak-offset-neq-ml-r]: { keccak(_A)        #Equals keccak(_B) +Int N } => #Bottom requires 0 <Int N andBool N <Int 32 [concrete(N), simplification]
endmodule
