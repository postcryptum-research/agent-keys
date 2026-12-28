// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

/// @title PolicyStorage - the storage of AgentPolicy, in one layout
/// @notice Where `AgentPolicy` keeps the mandates (issue #251). One layout,
/// so that the policy and the fixed code it reaches by DELEGATECALL read and
/// write the same storage through this library, without inheritance.
/// @dev Validation reads and writes this storage on the account's behalf,
/// and ERC-7562 lets a bundler admit that only for slots that belong to the
/// account: `keccak256(account ‖ x) + n` with a small `n`. So the account is
/// the innermost key of every mapping below, and everything else that names
/// an entry (the permission id, its epoch, a target and selector, a token, a
/// payee, a digest) is hashed into the outer key first. A nested mapping
/// with the account outermost holds the same data in slots a rule-enforcing
/// bundler refuses (issue #83). The `mandate` in the keys below is
/// `_mandate(id, epoch)` of `AgentPolicy`: one installation of a permission.
/// Inside the layout struct a mapping's slot is the struct's slot plus its
/// place, and a value's slot is still `keccak256(account ‖ x)` with the
/// account innermost.

/// A permission's mandate as installed, and its native-value counters.
/// Four storage slots: (`validUntil`, `epoch`, `maxValuePerOp`),
/// (`budget`, `spent`), (`validAfter`, `period`, `periodSeen`,
/// `nativeFace`, `hasTotal`, `maxFeePerGas`), (`total`, `totalSpent`). The
/// fourth is read and written only with `hasTotal`.
struct Config {
    // The mandate's last valid second, inclusive, as EntryPoint v0.7 reads it.
    // 2^48 - 1 seconds is about 8.9 million years
    uint48 validUntil; // 0 = not installed
    // Uninstalls of this id so far, part of every key of an installation
    // (`_mandate`); 2^32 - 1 uninstalls of one id is far past any use
    uint32 epoch; // bumps on uninstall so stale entries die
    // The most native value (wei) one operation may move, its Safe
    // transactions and batch legs included; 2^128 - 1 wei is about 3.4e20 ETH
    uint128 maxValuePerOp;
    // The most native value, plus the gas the account pays for itself, the
    // mandate may spend: over its whole life, or in each period. Same range
    uint128 budget;
    // What has been charged to `budget`, in the current period if there is
    // one; never above `budget`
    uint128 spent;
    // The mandate's first valid second, inclusive. Same range as `validUntil`
    uint48 validAfter; // 0 = from installation on
    // The budgets' window in seconds; 0 = one budget for the mandate's
    // whole life. Windows are counted from the Unix epoch: with 86400,
    // a day from midnight UTC. 2^32 - 1 seconds is over 136 years.
    uint32 period;
    // The window `spent` counts for, plus one; 0 before the first.
    // The operation names the window (`_enterPeriod`)
    uint48 periodSeen;
    // The mandate names an ERC-20 that moves the native balance (Arc's USDC):
    // what its token limit charges counts as native value too (#251). In the
    // third slot, with `validAfter`, `period` and `periodSeen`, which
    // validation reads already: every validation pays a warm read of it
    bool nativeFace;
    // The native budget has a total over the mandate's life (#470): the two
    // fields below. In the third slot too, so that a mandate without one
    // reads nothing more
    bool hasTotal;
    // The most an operation may offer per gas, its `maxFeePerGas` (#514): an
    // operation above it is refused. 0 for none, in the install forms from
    // before it. In the third slot too, which validation reads already.
    // 2^64 - 1 wei is over 18 ether per gas
    uint64 maxFeePerGas;
    // The most native value, plus the gas the account pays for itself, the
    // mandate may spend over its whole life, across its periods: at least
    // `budget`. Same range. Kept only with `hasTotal`
    uint128 total;
    // What has been charged to `total`; never above it. Kept only with
    // `hasTotal`: an earlier installation's stays until one with a total
    // writes it
    uint128 totalSpent;
}

/// The ERC-20 face of the native token a mandate names, per (mandate,
/// account): one slot.
struct NativeFacePin {
    // The token; one of the mandate's limited tokens
    address token;
    // 18 minus its decimals: what scales its amounts to native units
    uint8 shift;
}

/// What a mandate keeps of one of its venues, per (mandate, decoder,
/// account): two slots. A zero `codeHash` means the decoder is not one of
/// the mandate's venues.
struct VenuePin {
    // The decoder's code hash the owner pinned
    bytes32 codeHash;
    // keccak256 of the owner's config for the venue
    bytes32 configHash;
}

/// What a mandate keeps for one token, per (mandate, token, account):
/// three slots, (`maxPerOp`, `budget`), (`spent`, `set`, `payeesOnly`),
/// (`domainSeparator`). `tokenLimit()` returns it whole.
struct TokenLimit {
    // As `TokenCap.maxPerOp`
    uint128 maxPerOp;
    // As `TokenCap.budget`
    uint128 budget;
    // What has been charged to `budget`, in the current period if there
    // is one; never above `budget`
    uint128 spent;
    // True once the token has a limit; a token without one is unset
    bool set;
    // true: only the payees listed for the token may be paid or approved.
    // It sits before `domainSeparator`, so `tokenLimit()` returns the
    // separator as its sixth word (the fifth before payee lists).
    bool payeesOnly;
    // As `TokenCap.domainSeparator`: non-zero to allow x402 payments
    bytes32 domainSeparator;
}

/// What a mandate keeps beside a token's `TokenLimit`, or an id's, under a
/// budget per period, per (mandate, token, account): two slots, (`seen`,
/// `total`), (`totalSpent`). Beside the limit and not in it, so that what
/// `tokenLimit()` returns keeps its shape. The total shares the slot of the
/// window marker, which every charge under a period reads already, so that
/// a token without a total reads nothing more (#470).
struct TokenWindow {
    // The window the token's `spent` counts for, plus one; 0 before the
    // first. The operation names the window (`_enterPeriod`)
    uint48 seen;
    // The most of the token the mandate may move over its whole life,
    // across its periods: at least the token's budget. Same range as
    // `TokenCap.budget`. 0 = none; a total needs a period
    uint128 total;
    // What has been charged to `total`; never above it, and written only
    // with one
    uint128 totalSpent;
}

/// A registered x402 authorization, keyed by its EIP-712 digest. A
/// registered order is kept the same way, under its digest. Two slots.
struct Pending {
    // The amount charged to the token's budget; 0 marks no registration,
    // so nothing of value 0 is registered. Same range as `TokenCap.budget`
    uint128 value;
    // x402: the authorization's `validBefore` (the token takes it before
    // that second); an order: its `validTo` (fillable up to and at it).
    // `checkSignaturePolicy` vouches up to and at this second. 2^48 - 1
    // seconds is about 8.9 million years
    uint48 validBefore;
    // An order's venue, as `PolicyRules.venueTag` (never 0); 0 for an x402
    // authorization. A pause of the venue reaches the orders registered
    // before it (#251). In the first slot, which the signature check reads
    uint80 venueTag;
    // The token charged: the digest names it only through its domain
    address token;
}

/// What a mandate has charged for one thing paid at a venue that may give the
/// money back (#674): a job in an escrow. Per (mandate, venue and name, token,
/// account). Two slots.
struct Paid {
    // Charged and not returned. Same range as `TokenCap.budget`
    uint128 sum;
    // The part of `sum` charged in the period `chargedIn`; never above `sum`
    uint128 part;
    // The period of the last charge, as `PolicyLedger.PERIOD_NOW`: a mandate
    // with venues has periods
    uint48 chargedIn;
}

/// A paymaster a mandate names (#514), per (mandate, paymaster, account): one
/// slot. An operation naming any other paymaster is refused.
struct PaymasterPin {
    // The token it bills the account in, one of the mandate's limited tokens;
    // zero for a sponsor, for which nothing is charged
    address token;
    // The most of the token, in its smallest units, the owner lets it bill
    // for one native coin (10^18 wei) of gas; 0 for a sponsor. Each
    // operation through it is charged its most cost at this price. 2^88 - 1
    // is over 3 * 10^26 units
    uint88 price;
    // True once the mandate names the paymaster
    bool named;
}

// Who paused a module (#251, decision 2): the account (the owner) and the
// mandate's guardian. Shared by the policy's view and its install code.
uint8 constant PAUSED_BY_OWNER = 1;
uint8 constant PAUSED_BY_GUARDIAN = 2;

/// What a mandate keeps of a shape judge, per (mandate, selector, account):
/// one slot. A zero `judge` means no judge reads the selector.
struct ShapePin {
    // The judge, its code as the owner pinned it at install
    address judge;
    // Its role for the selector: `SHAPE_WALLET` or `SHAPE_BATCH`
    uint8 role;
    // Who paused the judge (#251, decision 2): bit 1 the account (the owner),
    // bit 2 the mandate's guardian; validation refuses the selector's calls
    // while any is set. In the pin's slot, so reading it costs nothing more
    uint8 paused;
}

library PolicyStorage {
    /// @dev The layout's slot: 0. The policy keeps nothing else in storage,
    /// and the code it reaches by DELEGATECALL reads it through this library
    /// only, so a namespaced slot (ERC-7201) would guard against nothing; at
    /// 0 every mapping keeps the slot it had as a state variable, in the same
    /// order, and an access costs what it cost then. A namespaced slot made
    /// the policy 544 bytes larger (2026-11-27).
    bytes32 internal constant SLOT = 0;

    /// The mandates and their counters.
    struct Layout {
    // Map of permission id => account => the mandate's limits and counters.
    // One `Config` per id, kept across installations; its `epoch` names the
    // current one
    mapping(bytes32 id => mapping(address account => Config)) configs;
    // Map of account => the number of its permissions with a mandate here; `isInitialized` reads it
    mapping(address account => uint256) usedIds;
    // Map of key => account => the kind of call the mandate allows: 0 none,
    // 1 a plain call, `SHAPE_WALLET` or `SHAPE_BATCH` a call that the
    // mandate's shape judge for its selector reads (issue #251).
    // key: `keccak256(mandate, target, selector)`
    mapping(bytes32 key => mapping(address account => uint8)) allowed;
    // Map of key => account => the token's limit and counter.
    // key: `keccak256(mandate, token)`
    mapping(bytes32 key => mapping(address account => TokenLimit)) tokens;
    // Map of key => account => a registered x402 authorization or order.
    // key: `keccak256(mandate, digest)`
    mapping(bytes32 key => mapping(address account => Pending)) x402;
    // Map of key => account => whether the token may reach the payee.
    // key: `keccak256(mandate, token, payee)`
    mapping(bytes32 key => mapping(address account => bool)) payees;
    // key: `keccak256(mandate, token)`. The window the token's `spent`
    // counts for, and the token's total over the mandate's life (#470), as
    // `TokenWindow` holds them. Beside `TokenLimit` and not in it, so that
    // what `tokenLimit()` returns keeps its shape.
    mapping(bytes32 key => mapping(address account => TokenWindow)) tokenPeriod;
    // Map of key => account => whether the mandate limits ids of the
    // ERC-6909 contract. key: `keccak256(mandate, token)`. The limits
    // themselves are `TokenLimit`s in `_tokens`, under `idAsset(token, id)`.
    mapping(bytes32 key => mapping(address account => bool)) idContracts;
    // key: `keccak256(mandate, digest)`. The window a registered
    // authorization or order was charged in, plus one; 0 without periods.
    mapping(bytes32 key => mapping(address account => uint48)) chargedIn;
    // Map of key => account => the venue's pinned code and config.
    // key: `keccak256(mandate, decoder)`
    mapping(bytes32 key => mapping(address account => VenuePin)) venues;
    // The venues an account has ever pinned in a mandate: each venue's own
    // contract, its decoder and its spender. None of them is a target for
    // the agent under any mandate of the account, whichever was installed
    // first: at the venue itself an order could be signed past the decoder
    // (CoW: `setPreSignature`), and the spender holds the owner's allowance
    // of the sold tokens (CoW: the vault relayer), so through it they would
    // leave past their caps and payee lists. Never cleared: an address that
    // was a venue stays out of reach. One path leads to a venue's own
    // contract: a call its decoder judged, as the leg after that call's
    // registration (`_judgeVenueCall`).
    mapping(address place => mapping(address account => bool)) venuePlaces;
    // Map of key => account => the shape judge the mandate pinned for a
    // selector, and its role (issue #251). key: `keccak256(mandate, selector)`
    mapping(bytes32 key => mapping(address account => ShapePin)) shapes;
    // Map of key => account => the guardian the owner named for the mandate:
    // it may pause the mandate's modules, never widen anything (#251,
    // decision 2). key: `keccak256(mandate)`
    mapping(bytes32 key => mapping(address account => address)) guardians;
    // Map of key => account => who paused the module, as in `ShapePin.paused`:
    // validation reads it for a venue decoder; a shape judge's pins carry
    // their own, read in validation, and this one is what `paused` answers.
    // key: `keccak256(mandate, module)`
    mapping(bytes32 key => mapping(address account => uint8)) modulePaused;
    // Map of key => account => the selectors a shape judge was pinned for at
    // install, packed from the high bytes, eight at most, so that `pause`
    // finds its pins without calling the judge. key: `keccak256(mandate, judge)`
    mapping(bytes32 key => mapping(address account => bytes32)) judgeSelectors;
    // Map of tag => account => who paused the venue the tag names, as
    // `modulePaused`, for `checkSignaturePolicy`: an order's record names its
    // venue by tag. tag: `PolicyRules.venueTag(mandate, decoder)`
    mapping(uint80 tag => mapping(address account => uint8)) venueTagPaused;
    // Map of key => account => the ERC-20 face of the native token the
    // mandate names (#251). key: the mandate
    mapping(bytes32 key => mapping(address account => NativeFacePin)) nativeFaces;
    // Map of key => account => a paymaster the mandate names, and what it may
    // bill (#514). key: `keccak256(mandate, paymaster)`
    mapping(bytes32 key => mapping(address account => PaymasterPin)) paymasters;
    // Map of key => account => what the mandate paid at a venue and may get
    // back (#674). key: `PolicyRules.paid`
    mapping(bytes32 key => mapping(address account => Paid)) paid;
    }

    /// @dev The layout, at its slot.
    /// @return l The storage the policy keeps its mandates in.
    function store() internal pure returns (Layout storage l) {
        bytes32 slot = SLOT;
        assembly ("memory-safe") {
            l.slot := slot
        }
    }
}
