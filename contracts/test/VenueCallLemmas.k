// A lemma for the proofs of contracts/test/VenueCallProof.t.sol under Kontrol
// (issue #225) and those of the P-256 modules and the gas sponsor (issue
// #663): the Kontrol workflow builds these harnesses with the module below,
// and no other with this file. What was run with and without it is in
// docs/FUZZING.md.
requires "foundry.md"

// A theorem, with no assumption in it.
module WORD-DIFFERENCE
    imports FOUNDRY
    imports INT-SYMBOLIC

    // The difference of two words is zero exactly when the words are equal.
    // solc's IR tests two words for equality by subtracting them. The policy
    // tests a call's hash against the registered one that way, and the
    // prover's own rule, that hashes of different data differ, is stated for
    // an equality of hashes and does not see one in a difference. Without
    // the lemma a proof fails on a path where two hashes collide.
    rule [word-difference-zero]: chop(X:Int -Int Y:Int) ==Int 0 => X ==Int Y
      requires #rangeUInt(256, X) andBool #rangeUInt(256, Y)
      [simplification, comm]

    rule [word-difference-zero-ml]: { chop(X:Int -Int Y:Int) #Equals 0 } => { X #Equals Y }
      requires #rangeUInt(256, X) andBool #rangeUInt(256, Y)
      [simplification, comm]
endmodule
