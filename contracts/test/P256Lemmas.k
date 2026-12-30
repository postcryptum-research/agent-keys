// A name for the curve's equation and a fact about shifts, for the proofs of
// contracts/test/P256ValidatorProof.t.sol, P256SignerProof.t.sol,
// TimelockProof.t.sol and P256RecoveryProof.t.sol under Kontrol (issue #663).
// The Kontrol workflow builds those harnesses, and the others of its job
// `modules`, with the first two modules below and WORD-DIFFERENCE of
// VenueCallLemmas.k, and no policy harness with this file.
// Two proofs of the signer take FACE-OFFSETS of NativeFaceLemmas.k as well.
// What was run with and without each is in docs/FUZZING.md.
requires "foundry.md"

// A definition, with no assumption in it.
module CURVE-EQUATION
    imports FOUNDRY
    imports INT-SYMBOLIC

    // Whether (X, Y) satisfies P-256's equation, as `P256Point.isOnCurve`
    // computes it. The rules say what the name stands for, and nothing says
    // when it holds. Of two unknown words the solver cannot tell whether the
    // equation can hold, and Kontrol gives a proof up where a branch is left
    // undecided. Under the name both branches are open, which is what the
    // statement is about: a key is taken on one and refused on the other.
    syntax Bool ::= #curveEquation ( Int , Int ) [symbol(curveEquation), function, total, no-evaluators, smtlib(curveEquation)]

    rule [curve-equation]:
      (((((X:Int *Int X) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951) *Int X) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
        +Int (115792089210356248762697446949407573530086143415290314195533631308867097853948 *Int X) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
        +Int 41058363725152142129326129780047268409114441015993725554835256314039467401291) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
      ==Int (Y:Int *Int Y) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
      => #curveEquation(X, Y)
      [simplification, comm]

    rule [curve-equation-ml]:
      { (((((X:Int *Int X) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951) *Int X) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
        +Int (115792089210356248762697446949407573530086143415290314195533631308867097853948 *Int X) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
        +Int 41058363725152142129326129780047268409114441015993725554835256314039467401291) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951
      #Equals (Y:Int *Int Y) modInt 115792089210356248762697446949407573530086143415290314195533631308867097853951 }
      => { true #Equals #curveEquation(X, Y) }
      [simplification, comm]
endmodule

// A theorem, with no assumption in it.
module SHIFTED-OUT
    imports FOUNDRY
    imports INT-SYMBOLIC

    // A number of N bits, shifted right by N, is 0. Kontrol has no rule for
    // it. The recovery's delay and its start are 48 bits each of one word, and
    // without the rule "no start is on record" stays open beside a delay whose
    // bits above the 48th are not 0: a proof then fails on a path no execution
    // takes.
    rule [shifted-out]: X:Int >>Int N:Int => 0
      requires 0 <=Int N andBool 0 <=Int X andBool X <Int 2 ^Int N
      [simplification, concrete(N), preserves-definedness]
endmodule

// Theorems, with no assumption in them, for contracts/test/ChannelDecoderProof.t.sol
// alone.
module WORD-DECREASE
    imports FOUNDRY
    imports INT-SYMBOLIC

    // A word less a constant that is no larger than it, as the EVM computes it:
    // the constant's complement N added, and 2^256 taken off once. Kontrol has
    // no rule for it. A deposit can be taken until the second before its end,
    // and without the rule "that second does not fit 48 bits" stays open beside
    // an end of 48 bits that is 2 or later: a proof then fails on a path no
    // execution takes.
    rule [word-decrease]: chop(X:Int +Int N:Int) => X +Int (N -Int pow256)
      requires #rangeUInt(256, X) andBool #rangeUInt(256, N) andBool pow256 <=Int X +Int N
      [simplification, concrete(N), preserves-definedness]

    // The number in W bytes, less something that is not negative, is below
    // 2^(8 * W) like the number itself. Kontrol has the rule for the number
    // alone. The deposit's end less the owner's life is such a difference, and
    // stays open the same way.
    rule [narrow-decrease-lt]: #asWord(B:Bytes) -Int Y:Int  <Int X:Int => true
      requires 0 <=Int Y andBool 2 ^Int (8 *Int minInt(32, lengthBytes(B))) <=Int X
      [simplification, preserves-definedness]
    rule [narrow-decrease-le]: #asWord(B:Bytes) -Int Y:Int <=Int X:Int => true
      requires 0 <=Int Y andBool 2 ^Int (8 *Int minInt(32, lengthBytes(B))) -Int 1 <=Int X
      [simplification, preserves-definedness]
    rule [narrow-decrease-ge]: X:Int <=Int #asWord(B:Bytes) -Int Y:Int => false
      requires 0 <=Int Y andBool 2 ^Int (8 *Int minInt(32, lengthBytes(B))) <=Int X
      [simplification, preserves-definedness]
    rule [narrow-decrease-gt]: X:Int  <Int #asWord(B:Bytes) -Int Y:Int => false
      requires 0 <=Int Y andBool 2 ^Int (8 *Int minInt(32, lengthBytes(B))) -Int 1 <=Int X
      [simplification, preserves-definedness]
endmodule
