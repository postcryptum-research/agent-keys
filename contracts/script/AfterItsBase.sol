// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

// Two contracts that tell which of solc's pipelines compiled them, and so what is
// compiled with them. Through the IR a base's constructor has run before a derived
// contract's variables get their values; in the direct pipeline it has not
// (https://docs.soliditylang.org/en/latest/ir-breaking-changes.html). No chain gets them.
abstract contract SetByItsConstructor {
    bool internal set;

    constructor() {
        set = true;
    }
}

contract AfterItsBase is SetByItsConstructor {
    bool public seen = set;
}
