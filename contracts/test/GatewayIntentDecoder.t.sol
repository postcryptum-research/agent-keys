// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {GatewayIntentDecoder} from "../src/venues/GatewayIntentDecoder.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {deployed} from "./Deployed.sol";

interface IGatewayVouches {
    function isValidSignature(bytes32 hash, bytes calldata signature) external view returns (bytes4);
}

interface IGatewayPull {
    function transferFrom(address from, address to, uint256 amount) external returns (bool);
}

/// Circle's Gateway wallet as far as the decoder and these tests use it,
/// written from Gateway's documentation and the wallet's views read on Arc
/// testnet: its domain and signing domain, the tokens it takes, the record
/// of burned specs, a deposit that pulls from the caller, and the functions
/// a mandate must never reach. `accept` is Circle's API with
/// `contractSigner: true`: it asks the depositor once, by ERC-1271, for the
/// intent's digest. `burn` is Circle's burn, signed by Circle's own key: it
/// does not ask the account again. The hashes are built here from the
/// fields, apart from the decoder's.
contract GatewayWalletStandIn {
    bytes32 internal constant TRANSFER_SPEC = keccak256(
        "TransferSpec(uint32 version,uint32 sourceDomain,uint32 destinationDomain,bytes32 sourceContract,bytes32 destinationContract,bytes32 sourceToken,bytes32 destinationToken,bytes32 sourceDepositor,bytes32 destinationRecipient,bytes32 sourceSigner,bytes32 destinationCaller,uint256 value,bytes32 salt,bytes hookData)"
    );
    bytes32 internal constant BURN_INTENT = keccak256(
        "BurnIntent(uint256 maxBlockHeight,uint256 maxFee,TransferSpec spec)TransferSpec(uint32 version,uint32 sourceDomain,uint32 destinationDomain,bytes32 sourceContract,bytes32 destinationContract,bytes32 sourceToken,bytes32 destinationToken,bytes32 sourceDepositor,bytes32 destinationRecipient,bytes32 sourceSigner,bytes32 destinationCaller,uint256 value,bytes32 salt,bytes hookData)"
    );

    uint32 public immutable domain;
    bytes32 public immutable domainSeparator;
    mapping(address token => bool) public isTokenSupported;
    mapping(bytes32 transferSpecHash => bool) public isTransferSpecHashUsed;
    mapping(address token => mapping(address depositor => uint256)) public availableBalance;
    mapping(address token => mapping(address depositor => mapping(address delegate => bool))) public isDelegate;
    mapping(bytes32 digest => bool) public accepted;
    /// Blocks a withdrawal waits, Sepolia's figure: the least `maxBlockHeight` Circle's API takes is this past the head.
    uint256 public withdrawalDelay = 50_400;

    constructor(uint32 domain_, bytes32 separator) {
        (domain, domainSeparator) = (domain_, separator);
    }

    function support(address token) external {
        isTokenSupported[token] = true;
    }

    function markUsed(bytes32 transferSpecHash) external {
        isTransferSpecHashUsed[transferSpecHash] = true;
    }

    function deposit(address token, uint256 value) external {
        require(isTokenSupported[token], "UnsupportedToken");
        IGatewayPull(token).transferFrom(msg.sender, address(this), value);
        availableBalance[token][msg.sender] += value;
    }

    function depositFor(address token, address depositor, uint256 value) external {
        IGatewayPull(token).transferFrom(msg.sender, address(this), value);
        availableBalance[token][depositor] += value;
    }

    function addDelegate(address token, address delegate) external {
        isDelegate[token][msg.sender][delegate] = true;
    }

    function removeDelegate(address token, address delegate) external {
        isDelegate[token][msg.sender][delegate] = false;
    }

    function initiateWithdrawal(address token, uint256 value) external {
        availableBalance[token][msg.sender] -= value;
    }

    function withdraw(address) external {}

    /// Circle's API: the depositor is asked once, for this intent's digest.
    function accept(GatewayIntentDecoder.Intent memory i, bytes calldata signature) external {
        bytes32 digest = digestOf(i);
        address depositor = address(uint160(uint256(i.sourceDepositor)));
        require(IGatewayVouches(depositor).isValidSignature(digest, signature) == 0x1626ba7e, "invalid signature");
        accepted[digest] = true;
    }

    /// Circle's burn: its own signature, an intent it accepted, a fee within the intent's cap, once.
    function burn(GatewayIntentDecoder.Intent memory i, uint256 fee) external {
        require(accepted[digestOf(i)], "not accepted");
        require(fee <= i.maxFee, "BurnFeeTooHighAtIndex");
        bytes32 h = specHashOf(i);
        require(!isTransferSpecHashUsed[h], "TransferSpecHashUsed");
        isTransferSpecHashUsed[h] = true;
        address token = address(uint160(uint256(i.sourceToken)));
        address depositor = address(uint160(uint256(i.sourceDepositor)));
        availableBalance[token][depositor] -= i.value + fee;
    }

    function digestOf(GatewayIntentDecoder.Intent memory i) public view returns (bytes32) {
        bytes32 spec = keccak256(
            bytes.concat(
                abi.encode(
                    TRANSFER_SPEC,
                    i.version,
                    i.sourceDomain,
                    i.destinationDomain,
                    i.sourceContract,
                    i.destinationContract,
                    i.sourceToken
                ),
                abi.encode(
                    i.destinationToken,
                    i.sourceDepositor,
                    i.destinationRecipient,
                    i.sourceSigner,
                    i.destinationCaller,
                    i.value,
                    i.salt,
                    keccak256("")
                )
            )
        );
        bytes32 structHash = keccak256(abi.encode(BURN_INTENT, i.maxBlockHeight, i.maxFee, spec));
        return keccak256(abi.encodePacked(hex"1901", domainSeparator, structHash));
    }

    /// The `keccak256` of the spec's byte encoding: magic, three four-byte words, ten words, an empty `hookData`.
    function specHashOf(GatewayIntentDecoder.Intent memory i) public pure returns (bytes32) {
        return keccak256(
            bytes.concat(
                abi.encodePacked(bytes4(0xca85def7), i.version, i.sourceDomain, i.destinationDomain),
                abi.encodePacked(i.sourceContract, i.destinationContract, i.sourceToken, i.destinationToken),
                abi.encodePacked(i.sourceDepositor, i.destinationRecipient, i.sourceSigner, i.destinationCaller),
                abi.encodePacked(i.value, i.salt, uint32(0))
            )
        );
    }
}

/// The design's vector: an intent from Arc testnet to Base Sepolia, read
/// against the deployed wallet on Arc testnet. The wallet, the minter and
/// the tokens are those of the test networks, the account the project's
/// (docs/CIRCLE.md).
library GatewayVector {
    address internal constant WALLET = 0x0077777d7EBA4688BDeF3E311b846F25870A19B9;
    address internal constant MINTER = 0x0022222ABE238Cc2C7Bb1f21003F0a260052475B;
    address internal constant ARC_USDC = 0x3600000000000000000000000000000000000000;
    address internal constant ARC_EURC = 0x89B50855Aa3bE2F677cD6303Cec089B5F319D72a;
    address internal constant BASE_SEPOLIA_USDC = 0x036CbD53842c5426634e7929541eC2318f3dCF7e;
    address internal constant ACCOUNT = 0xae7b1a3f214d27C55129896CD92B742C311C8BC8;
    bytes32 internal constant SEPARATOR = 0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34;
    uint32 internal constant ARC = 26;
    uint32 internal constant BASE_SEPOLIA = 6;
    uint48 internal constant UNTIL = 1_800_000_000;

    function w(address a) internal pure returns (bytes32) {
        return bytes32(uint256(uint160(a)));
    }

    function intent() internal pure returns (GatewayIntentDecoder.Intent memory i) {
        i.maxBlockHeight = 79_300_000;
        i.maxFee = 10_000;
        i.version = 1;
        i.sourceDomain = ARC;
        i.destinationDomain = BASE_SEPOLIA;
        i.sourceContract = w(WALLET);
        i.destinationContract = w(MINTER);
        i.sourceToken = w(ARC_USDC);
        i.destinationToken = w(BASE_SEPOLIA_USDC);
        i.sourceDepositor = w(ACCOUNT);
        i.destinationRecipient = w(ACCOUNT);
        i.sourceSigner = w(ACCOUNT);
        i.value = 1_000_000;
        i.salt = 0x1111111111111111111111111111111111111111111111111111111111111111;
        i.vouchUntil = UNTIL;
    }
}

/// The Gateway decoder on its own, without the policy: what it lets
/// through, what it refuses, and that its digest is the one Gateway's
/// deployed wallet computes.
contract GatewayIntentDecoderTest is Test {
    address internal constant WALLET = GatewayVector.WALLET;
    address internal constant MINTER = GatewayVector.MINTER;
    address internal constant ARC_USDC = GatewayVector.ARC_USDC;
    address internal constant ARC_EURC = GatewayVector.ARC_EURC;
    address internal constant BASE_SEPOLIA_USDC = GatewayVector.BASE_SEPOLIA_USDC;
    address internal constant ACCOUNT = GatewayVector.ACCOUNT;
    bytes32 internal constant SEPARATOR = GatewayVector.SEPARATOR;
    uint32 internal constant ARC = GatewayVector.ARC;
    uint32 internal constant BASE_SEPOLIA = GatewayVector.BASE_SEPOLIA;
    uint48 internal constant UNTIL = GatewayVector.UNTIL;
    uint32 internal constant LIFE = 1 hours;
    uint256 internal constant CAP = 2_010_000;

    address internal recipient = makeAddr("a listed recipient");
    GatewayWalletStandIn internal wallet;
    GatewayIntentDecoder internal decoder;

    function setUp() public {
        // the stand-in at the wallet's address, as Arc testnet's: domain 26
        deployCodeTo("GatewayIntentDecoder.t.sol:GatewayWalletStandIn", abi.encode(ARC, SEPARATOR), WALLET);
        wallet = GatewayWalletStandIn(WALLET);
        wallet.support(ARC_USDC);
        wallet.support(ARC_EURC);
        decoder = GatewayIntentDecoder(deployed("GatewayIntentDecoder", abi.encode(WALLET)));
    }

    function _w(address a) internal pure returns (bytes32) {
        return GatewayVector.w(a);
    }

    /// Two routes from Arc testnet to Base Sepolia in USDC: to the account itself, and to one listed recipient.
    function _config() internal view returns (GatewayIntentDecoder.Config memory c) {
        c.maxLife = LIFE;
        c.deposits = true;
        c.routes = new GatewayIntentDecoder.Route[](2);
        c.routes[0] = GatewayIntentDecoder.Route(ARC_USDC, BASE_SEPOLIA, MINTER, BASE_SEPOLIA_USDC, address(0), CAP);
        c.routes[1] = GatewayIntentDecoder.Route(ARC_USDC, BASE_SEPOLIA, MINTER, BASE_SEPOLIA_USDC, recipient, CAP);
    }

    function _intent() internal pure returns (GatewayIntentDecoder.Intent memory) {
        return GatewayVector.intent();
    }

    function _judge(GatewayIntentDecoder.Intent memory i)
        internal
        view
        returns (address, uint256, uint48, uint48, bytes32)
    {
        return decoder.judge(ACCOUNT, abi.encode(_config()), abi.encode(i));
    }

    function _refused(GatewayIntentDecoder.Intent memory i, bytes memory why) internal {
        vm.expectRevert(why);
        decoder.judge(ACCOUNT, abi.encode(_config()), abi.encode(i));
    }

    function _deposit(address token, uint256 value) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(bytes4(0x47e7ef24), token, value);
    }

    // --- the wallet and Gateway's constants ---

    function test_constructor_readsTheWallet() public view {
        assertEq(decoder.venue(), WALLET);
        assertEq(decoder.spender(), WALLET, "the wallet takes a deposit itself");
        assertEq(decoder.domain(), ARC);
        assertEq(decoder.VERSION(), "0.1.0");
        // Gateway's domain: a name and a version, no chain and no contract
        bytes32 separator = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version)"), keccak256("GatewayWallet"), keccak256("1")
            )
        );
        assertEq(decoder.DOMAIN_SEPARATOR(), separator);
        assertEq(separator, SEPARATOR, "the domainSeparator() of the wallet on all three test networks");
        assertEq(decoder.TRANSFER_SPEC_TYPE_HASH(), 0x44409c7ba8872720f5fc290d2788c2d70a3905b7ca1cdb2ffa152791a69e089b);
        assertEq(decoder.BURN_INTENT_TYPE_HASH(), 0x8b99d17a83a2dd1add9fc2a450e22732c7e8564aa110ab99c20485a7a10ba37c);
        assertEq(decoder.DEPOSIT(), bytes4(keccak256("deposit(address,uint256)")));
    }

    /// The domain is the wallet's, read when the decoder is built: one built
    /// for Base Sepolia's wallet (domain 6) refuses an intent from Arc's.
    function test_constructor_theDomainIsTheWallets() public {
        GatewayIntentDecoder there = GatewayIntentDecoder(
            deployed("GatewayIntentDecoder", abi.encode(address(new GatewayWalletStandIn(BASE_SEPOLIA, SEPARATOR))))
        );
        assertEq(there.domain(), BASE_SEPOLIA);
        GatewayIntentDecoder.Intent memory i = _intent();
        i.sourceContract = _w(there.venue());
        vm.expectRevert(GatewayIntentDecoder.NotThisWallet.selector);
        there.judge(ACCOUNT, abi.encode(_config()), abi.encode(i));
        i.sourceDomain = BASE_SEPOLIA;
        there.judge(ACCOUNT, abi.encode(_config()), abi.encode(i));
    }

    /// Builds a decoder through a call of its own, so that an expected
    /// revert is the constructor's and the test goes on after it: forge
    /// (1.8.5) ends a test at a reverting `new` that `expectRevert` names.
    function build(address wallet_) external returns (address) {
        return deployed("GatewayIntentDecoder", abi.encode(wallet_));
    }

    function test_constructor_refusesNoCodeAndAnotherSigningDomain() public {
        address nothing = makeAddr("no code here");
        vm.expectRevert(GatewayIntentDecoder.NotAContract.selector);
        this.build(nothing);
        // a contract whose intents are signed in another domain: the decoder's digests would be none it asks for
        GatewayWalletStandIn other = new GatewayWalletStandIn(ARC, keccak256("another domain"));
        vm.expectRevert(GatewayIntentDecoder.NotGatewaysDomain.selector);
        this.build(address(other));
        // a contract without the view at all
        vm.expectRevert();
        this.build(address(this));
        // and the wallet's own signing domain: built
        assertEq(GatewayIntentDecoder(this.build(WALLET)).venue(), WALLET);
    }

    /// The design's vector: the struct hash the deployed wallet on Arc testnet
    /// answered (`getTypedDataHash`, read on 2026-12-18 and again on
    /// 2026-12-19), the digest over it, and the spec's hash the wallet records.
    function test_theVectorReadFromTheArcWallet() public view {
        GatewayIntentDecoder.Intent memory i = _intent();
        (,,,, bytes32 digest) = _judge(i);
        assertEq(digest, 0x295c29a5fee14dde6e6b27c3d7e5f527de0d9f7ff8e60eb8688e296ee117256e);
        // the struct hash the wallet gave, under the domain, is that digest
        bytes32 structHash = 0xef8b16ef90995a9700e341f60d9fbcfdea1e0325e17793e8e81bf52a18bcf514;
        assertEq(digest, keccak256(abi.encodePacked(hex"1901", SEPARATOR, structHash)));
        // the stand-in hashes as the wallet does
        assertEq(wallet.digestOf(i), digest);
        assertEq(wallet.specHashOf(i), 0x4731cdd18308114183d6acb81aab637b3cf13f555f4ec5a9f07bf50b2ee2c963);
    }

    /// The digest against a second implementation of EIP-712 (forge's), with
    /// the transfer spec as a nested type and an empty `hookData`.
    function test_digest_agreesWithAnIndependentEip712() public view {
        GatewayIntentDecoder.Intent memory i = _intent();
        (,,,, bytes32 digest) = _judge(i);
        assertEq(digest, vm.eip712HashTypedData(_json(i)));
        // and with other values in every field the vector leaves at zero or repeats
        i.destinationRecipient = _w(recipient);
        i.destinationCaller = _w(ACCOUNT);
        i.maxBlockHeight = type(uint256).max;
        i.maxFee = CAP;
        i.value = 123_456_789;
        i.salt = keccak256("another salt");
        (,,,, digest) = _judge(i);
        assertEq(digest, vm.eip712HashTypedData(_json(i)));
    }

    function _json(GatewayIntentDecoder.Intent memory i) internal pure returns (string memory json) {
        json = string.concat(
            '{"types":{"EIP712Domain":[{"name":"name","type":"string"},{"name":"version","type":"string"}],',
            '"BurnIntent":[{"name":"maxBlockHeight","type":"uint256"},{"name":"maxFee","type":"uint256"},{"name":"spec","type":"TransferSpec"}],',
            '"TransferSpec":[{"name":"version","type":"uint32"},{"name":"sourceDomain","type":"uint32"},{"name":"destinationDomain","type":"uint32"},{"name":"sourceContract","type":"bytes32"},{"name":"destinationContract","type":"bytes32"},{"name":"sourceToken","type":"bytes32"},{"name":"destinationToken","type":"bytes32"},{"name":"sourceDepositor","type":"bytes32"},{"name":"destinationRecipient","type":"bytes32"},{"name":"sourceSigner","type":"bytes32"},{"name":"destinationCaller","type":"bytes32"},{"name":"value","type":"uint256"},{"name":"salt","type":"bytes32"},{"name":"hookData","type":"bytes"}]},',
            '"primaryType":"BurnIntent","domain":{"name":"GatewayWallet","version":"1"},"message":{"maxBlockHeight":"',
            vm.toString(i.maxBlockHeight),
            '","maxFee":"',
            vm.toString(i.maxFee),
            '","spec":{"version":',
            vm.toString(uint256(i.version)),
            ',"sourceDomain":',
            vm.toString(uint256(i.sourceDomain)),
            ',"destinationDomain":',
            vm.toString(uint256(i.destinationDomain))
        );
        json = string.concat(
            json,
            ',"sourceContract":"',
            vm.toString(i.sourceContract),
            '","destinationContract":"',
            vm.toString(i.destinationContract),
            '","sourceToken":"',
            vm.toString(i.sourceToken),
            '","destinationToken":"',
            vm.toString(i.destinationToken),
            '","sourceDepositor":"',
            vm.toString(i.sourceDepositor)
        );
        json = string.concat(
            json,
            '","destinationRecipient":"',
            vm.toString(i.destinationRecipient),
            '","sourceSigner":"',
            vm.toString(i.sourceSigner),
            '","destinationCaller":"',
            vm.toString(i.destinationCaller),
            '","value":"',
            vm.toString(i.value),
            '","salt":"',
            vm.toString(i.salt),
            '","hookData":"0x"}}}'
        );
    }

    /// Every field of Gateway's intent is in the digest; `vouchUntil`, the decoder's own, is not.
    function test_everyFieldOfTheIntentIsInTheDigest() public view {
        (,,,, bytes32 base) = _judge(_intent());
        bytes memory encoded = abi.encode(_intent());
        // words 0 and 1 (the intent's), 2 to 14 (the spec's); flip the lowest bit of each
        for (uint256 k; k < 15; k++) {
            bytes memory changed = bytes.concat(encoded);
            changed[32 * k + 31] ^= 0x01;
            GatewayIntentDecoder.Intent memory i = abi.decode(changed, (GatewayIntentDecoder.Intent));
            assertTrue(wallet.digestOf(i) != base, "the wallet's digest changes with the word");
            // where the decoder still allows the changed intent, its digest is the wallet's
            try decoder.judge(ACCOUNT, abi.encode(_config()), changed) returns (
                address, uint256, uint48, uint48, bytes32 digest
            ) {
                assertEq(digest, wallet.digestOf(i));
            } catch {}
        }
        // vouchUntil is the account's word, not Gateway's
        GatewayIntentDecoder.Intent memory later = _intent();
        later.vouchUntil = UNTIL + 1;
        (,,,, bytes32 same) = _judge(later);
        assertEq(same, base);
    }

    // --- what an allowed intent costs ---

    function test_judge_theVectorIsAllowed() public view {
        (address token, uint256 mostSold, uint48 notBefore, uint48 validTo,) = _judge(_intent());
        assertEq(token, ARC_USDC);
        assertEq(mostSold, 1_010_000, "its value and its fee cap");
        assertEq(validTo, UNTIL, "vouched for until vouchUntil");
        assertEq(notBefore, UNTIL - LIFE, "registered no earlier than its life before its end");
    }

    function test_judge_aShortEndHasNoEarliestTime() public view {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.vouchUntil = LIFE;
        (,,, uint48 validTo,) = _judge(i);
        assertEq(validTo, LIFE);
        (,, uint48 notBefore,,) = _judge(i);
        assertEq(notBefore, 0);
    }

    // --- each rule, refused on its own ---

    function test_judge_versionOneOnly() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.version = 2;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.OtherVersion.selector, uint32(2)));
        i.version = 0;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.OtherVersion.selector, uint32(0)));
    }

    function test_judge_fromThisChainsWalletOnly() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.sourceDomain = BASE_SEPOLIA;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NotThisWallet.selector));
        i = _intent();
        i.sourceContract = _w(makeAddr("another wallet"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NotThisWallet.selector));
        // the wallet's address with a bit above its 160 bits is another word
        i = _intent();
        i.sourceContract = bytes32(uint256(uint160(WALLET)) | (1 << 160));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NotThisWallet.selector));
    }

    function test_judge_theAccountsBalanceAndSignatureOnly() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.sourceDepositor = _w(makeAddr("another depositor"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NotTheAccountsIntent.selector));
        // a delegate's signature over the account's balance
        i = _intent();
        i.sourceSigner = _w(makeAddr("a delegate"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NotTheAccountsIntent.selector));
    }

    function test_judge_aListedRouteOnly() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        // another destination: Sepolia's domain, 0, is no sentinel
        i.destinationDomain = 0;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.RouteNotListed.selector));
        i = _intent();
        i.destinationContract = _w(makeAddr("another minter"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.RouteNotListed.selector));
        i = _intent();
        i.destinationToken = _w(makeAddr("another token there"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.RouteNotListed.selector));
        // a token the wallet takes, but on no route
        i = _intent();
        i.sourceToken = _w(ARC_EURC);
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.RouteNotListed.selector));
    }

    /// #820: a route without a destination contract or a destination token,
    /// which `checkConfig` refuses, matches no intent in `judge` either: not
    /// one that names the same nothing.
    function test_judge_aRouteWithoutADestinationMatchesNothing() public {
        GatewayIntentDecoder.Config memory c = _config();
        GatewayIntentDecoder.Intent memory i = _intent();
        (c.routes[0].destinationContract, c.routes[1].destinationContract) = (address(0), address(0));
        i.destinationContract = bytes32(0);
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.checkConfig(abi.encode(c));
        vm.expectRevert(GatewayIntentDecoder.RouteNotListed.selector);
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(i));
        c = _config();
        i = _intent();
        (c.routes[0].destinationToken, c.routes[1].destinationToken) = (address(0), address(0));
        i.destinationToken = bytes32(0);
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.checkConfig(abi.encode(c));
        vm.expectRevert(GatewayIntentDecoder.RouteNotListed.selector);
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(i));
    }

    function test_judge_theAccountOrTheRoutesRecipientOnly() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        // the account's own address there, and the one recipient listed: both pass
        _judge(i);
        i.destinationRecipient = _w(recipient);
        _judge(i);
        // anybody else is refused
        i.destinationRecipient = _w(makeAddr("anybody else"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.RecipientNotListed.selector, i.destinationRecipient));
        // a recipient listed on one route is not one of another: without the second route, refused
        GatewayIntentDecoder.Config memory c = _config();
        GatewayIntentDecoder.Route[] memory one = new GatewayIntentDecoder.Route[](1);
        one[0] = c.routes[0];
        c.routes = one;
        i.destinationRecipient = _w(recipient);
        vm.expectRevert(abi.encodeWithSelector(GatewayIntentDecoder.RecipientNotListed.selector, _w(recipient)));
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(i));
        // and a route to the recipient only does not take the account
        one[0] = _config().routes[1];
        i.destinationRecipient = _w(ACCOUNT);
        vm.expectRevert(abi.encodeWithSelector(GatewayIntentDecoder.RecipientNotListed.selector, _w(ACCOUNT)));
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(i));
    }

    function test_judge_theMintIsAnyonesOrTheAccounts() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.destinationCaller = _w(ACCOUNT);
        _judge(i);
        i.destinationCaller = _w(makeAddr("a third party"));
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.MintHeldByAnother.selector, i.destinationCaller));
    }

    function test_judge_somethingToSend() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.value = 0;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NothingToMove.selector));
    }

    function test_judge_theFeeCap() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.maxFee = CAP;
        (, uint256 mostSold,,,) = _judge(i);
        assertEq(mostSold, i.value + CAP);
        i.maxFee = CAP + 1;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.FeeAboveTheCap.selector, CAP + 1));
        // a value and a fee whose sum does not fit: refused, not cut
        GatewayIntentDecoder.Config memory c = _config();
        c.routes[0].maxFee = type(uint256).max;
        i.maxFee = type(uint256).max;
        vm.expectRevert();
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(i));
    }

    function test_judge_anEndToTheAccountsWord() public {
        GatewayIntentDecoder.Intent memory i = _intent();
        i.vouchUntil = 0;
        _refused(i, abi.encodeWithSelector(GatewayIntentDecoder.NeverEnds.selector));
    }

    /// `maxBlockHeight` is a block of this chain, which validation may not
    /// read: any value passes, and it is in the digest.
    function test_judge_theBlockHeightIsTheAgentsToChoose() public view {
        GatewayIntentDecoder.Intent memory i = _intent();
        uint256[3] memory heights = [uint256(0), 1, type(uint256).max];
        for (uint256 k; k < 3; k++) {
            i.maxBlockHeight = heights[k];
            (,,,, bytes32 digest) = _judge(i);
            assertEq(digest, wallet.digestOf(i));
        }
    }

    /// Exactly sixteen words, each in its canonical form: nothing rides along
    /// outside the hash, and no word reads as one thing here and another at Gateway.
    function test_judge_refusesAnythingButSixteenCanonicalWords() public {
        bytes memory order = abi.encode(_intent());
        bytes memory config = abi.encode(_config());
        vm.expectRevert(GatewayIntentDecoder.NotAnIntent.selector);
        decoder.judge(ACCOUNT, config, bytes.concat(order, bytes32(0)));
        bytes memory short = new bytes(order.length - 32);
        for (uint256 k; k < short.length; k++) {
            short[k] = order[k];
        }
        vm.expectRevert(GatewayIntentDecoder.NotAnIntent.selector);
        decoder.judge(ACCOUNT, config, short);
        vm.expectRevert(GatewayIntentDecoder.NotAnIntent.selector);
        decoder.judge(ACCOUNT, config, "");

        // dirty upper bits in the version (word 2), the two domains (3, 4) and vouchUntil (15)
        uint256[4] memory words = [uint256(2), 3, 4, 15];
        for (uint256 k; k < 4; k++) {
            bytes memory dirty = abi.encode(_intent());
            dirty[words[k] * 32] = 0x01;
            vm.expectRevert();
            decoder.judge(ACCOUNT, config, dirty);
        }
    }

    // --- the deposit ---

    function test_deposit_aRoutesTokenIntoTheWallet() public view {
        bytes memory call = _deposit(ARC_USDC, 5e6);
        (address token, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest) =
            decoder.judge(ACCOUNT, abi.encode(_config()), call);
        assertEq(token, ARC_USDC, "named: it must keep a limit in the mandate");
        assertEq(mostSold, 0, "not charged");
        assertEq(notBefore, 0);
        assertEq(validTo, 0, "a call, not an order");
        assertEq(digest, VenueCalls.digest(0, call), "that call, with no value");
    }

    function test_deposit_refusals() public {
        bytes memory config = abi.encode(_config());
        // a token the wallet takes, on no route
        vm.expectRevert(abi.encodeWithSelector(GatewayIntentDecoder.TokenNotListed.selector, ARC_EURC));
        decoder.judge(ACCOUNT, config, _deposit(ARC_EURC, 5e6));
        // nothing
        vm.expectRevert(GatewayIntentDecoder.NothingToMove.selector);
        decoder.judge(ACCOUNT, config, _deposit(ARC_USDC, 0));
        // a token word with a bit above its address: one reading
        bytes memory dirty = _deposit(ARC_USDC, 5e6);
        dirty[4] = 0x01;
        vm.expectRevert();
        decoder.judge(ACCOUNT, config, dirty);
        // the owner did not allow deposits
        GatewayIntentDecoder.Config memory c = _config();
        c.deposits = false;
        vm.expectRevert(GatewayIntentDecoder.DepositsNotAllowed.selector);
        decoder.judge(ACCOUNT, abi.encode(c), _deposit(ARC_USDC, 5e6));
    }

    /// Every other call of the wallet: the three of the deposit's length by
    /// their selector, the others by their length.
    function test_deposit_everyOtherWalletCallIsRefused() public {
        bytes memory config = abi.encode(_config());
        address delegate = makeAddr("a delegate");
        bytes[3] memory sameLength = [
            abi.encodeCall(GatewayWalletStandIn.addDelegate, (ARC_USDC, delegate)),
            abi.encodeCall(GatewayWalletStandIn.removeDelegate, (ARC_USDC, delegate)),
            abi.encodeCall(GatewayWalletStandIn.initiateWithdrawal, (ARC_USDC, 5e6))
        ];
        for (uint256 k; k < 3; k++) {
            assertEq(sameLength[k].length, 68);
            vm.expectRevert(abi.encodeWithSelector(GatewayIntentDecoder.NotADeposit.selector, bytes4(sameLength[k])));
            decoder.judge(ACCOUNT, config, sameLength[k]);
        }
        bytes[2] memory others = [
            abi.encodeCall(GatewayWalletStandIn.depositFor, (ARC_USDC, ACCOUNT, 5e6)),
            abi.encodeCall(GatewayWalletStandIn.withdraw, (ARC_USDC))
        ];
        for (uint256 k; k < 2; k++) {
            vm.expectRevert(GatewayIntentDecoder.NotAnIntent.selector);
            decoder.judge(ACCOUNT, config, others[k]);
        }
    }

    // --- the config ---

    /// `judge` does not rest on `checkConfig`: a route twice (which fee cap
    /// would hold?) and more than sixteen routes allow nothing.
    function test_judge_doesNotRestOnCheckConfig() public {
        GatewayIntentDecoder.Config memory c = _config();
        c.routes[1] = c.routes[0];
        vm.expectRevert(GatewayIntentDecoder.RouteListedTwice.selector);
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(_intent()));
        // the account named outright beside a route of no recipient: the same route twice for this account
        c = _config();
        c.routes[1].recipient = ACCOUNT;
        vm.expectRevert(GatewayIntentDecoder.RouteListedTwice.selector);
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(_intent()));
        // seventeen routes, for an intent and for a deposit
        c = _manyRoutes(17);
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(_intent()));
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.judge(ACCOUNT, abi.encode(c), _deposit(ARC_USDC, 1));
    }

    /// `n` routes, the matching one last.
    function _manyRoutes(uint256 n) internal view returns (GatewayIntentDecoder.Config memory c) {
        c = _config();
        c.routes = new GatewayIntentDecoder.Route[](n);
        for (uint256 k; k + 1 < n; k++) {
            c.routes[k] =
                GatewayIntentDecoder.Route(ARC_USDC, uint32(100 + k), MINTER, BASE_SEPOLIA_USDC, address(0), CAP);
        }
        c.routes[n - 1] = _config().routes[0];
    }

    /// The account vouches for an intent at most an hour (the owner's answer
    /// of 2026-12-19): a config of 3600 s passes `checkConfig` and is judged,
    /// one of 3601 s is refused by both, since the policy's install pins a
    /// config without asking `checkConfig`.
    function test_theLongestLifeIsAnHour() public {
        assertEq(decoder.MAX_LIFE(), 3600);
        GatewayIntentDecoder.Config memory c = _config();
        c.maxLife = 3600;
        assertTrue(decoder.checkConfig(abi.encode(c)));
        (,, uint48 notBefore,,) = decoder.judge(ACCOUNT, abi.encode(c), abi.encode(_intent()));
        assertEq(notBefore, UNTIL - 3600);
        decoder.judge(ACCOUNT, abi.encode(c), _deposit(ARC_USDC, 5e6));

        c.maxLife = 3601;
        _badConfig(c);
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.judge(ACCOUNT, abi.encode(c), abi.encode(_intent()));
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.judge(ACCOUNT, abi.encode(c), _deposit(ARC_USDC, 5e6));
        c.maxLife = type(uint32).max;
        _badConfig(c);
    }

    function test_checkConfig() public {
        assertTrue(decoder.checkConfig(abi.encode(_config())));
        assertTrue(decoder.checkConfig(abi.encode(_manyRoutes(16))));

        GatewayIntentDecoder.Config memory c = _config();
        c.maxLife = 0;
        _badConfig(c);

        c = _config();
        c.routes = new GatewayIntentDecoder.Route[](0);
        _badConfig(c);

        _badConfig(_manyRoutes(17));

        c = _config();
        c.routes[1] = c.routes[0]; // a route twice
        _badConfig(c);

        c = _config();
        c.routes[0].destinationContract = address(0);
        _badConfig(c);

        c = _config();
        c.routes[0].destinationToken = address(0);
        _badConfig(c);

        c = _config();
        c.routes[0].sourceToken = makeAddr("a token the wallet does not take");
        _badConfig(c);
    }

    function _badConfig(GatewayIntentDecoder.Config memory c) internal {
        vm.expectRevert(GatewayIntentDecoder.InvalidConfig.selector);
        decoder.checkConfig(abi.encode(c));
    }

    // --- untouched ---

    function test_untouched_readsTheWalletsRecordOfTheSpec() public {
        bytes memory order = abi.encode(_intent());
        assertTrue(decoder.untouched(ACCOUNT, order));
        wallet.markUsed(0x4731cdd18308114183d6acb81aab637b3cf13f555f4ec5a9f07bf50b2ee2c963);
        assertFalse(decoder.untouched(ACCOUNT, order), "burned");
        // another salt is another spec
        GatewayIntentDecoder.Intent memory i = _intent();
        i.salt = bytes32(0);
        assertTrue(decoder.untouched(ACCOUNT, abi.encode(i)));
        // a deposit is made at once: nothing of it is left
        assertFalse(decoder.untouched(ACCOUNT, _deposit(ARC_USDC, 5e6)));
    }

    // --- inside validation ---

    /// Sixteen routes, the matching one last: well inside the gas the policy gives a decoder (150,000).
    function test_theJudgmentAtTheLimits_isInsideTheGasBound() public {
        bytes memory config = abi.encode(_manyRoutes(16));
        bytes memory order = abi.encode(_intent());
        uint256 before = gasleft();
        decoder.judge(ACCOUNT, config, order);
        uint256 used = before - gasleft();
        emit log_named_uint("gas of judge, sixteen routes", used);
        assertLt(used, 75_000, "under half of the policy's bound");
    }

    /// ERC-7562 (house rule 4): the decoder reads no storage, its own or the
    /// wallet's, while it judges, and its code has none of the opcodes a
    /// validation may not run: no clock, no block, no storage, no calls but
    /// static ones, which only `untouched` and `checkConfig` make.
    function test_theJudgmentReadsNoStorageAndNoClock() public {
        vm.record();
        decoder.judge(ACCOUNT, abi.encode(_config()), abi.encode(_intent()));
        decoder.judge(ACCOUNT, abi.encode(_config()), _deposit(ARC_USDC, 5e6));
        (bytes32[] memory reads, bytes32[] memory writes) = vm.accesses(address(decoder));
        assertEq(reads.length + writes.length, 0, "the decoder's storage");
        (reads, writes) = vm.accesses(WALLET);
        assertEq(reads.length + writes.length, 0, "the wallet's storage");

        bytes memory code = address(decoder).code;
        assertGt(code.length, 0);
        // TIMESTAMP, NUMBER, BLOCKHASH, COINBASE, PREVRANDAO, GASLIMIT, BASEFEE, BLOBHASH, BLOBBASEFEE,
        // BALANCE, ORIGIN, GASPRICE, SELFBALANCE, SLOAD, SSTORE, TLOAD, TSTORE, CREATE, CALL, CALLCODE,
        // DELEGATECALL, CREATE2, SELFDESTRUCT
        bytes memory banned = hex"42434041444548494a31323a4754555c5df0f1f2f4f5ff";
        uint256 mask;
        for (uint256 b; b < banned.length; b++) {
            mask |= 1 << uint8(banned[b]);
        }
        for (uint256 k; k < code.length; k++) {
            uint8 op = uint8(code[k]);
            assertEq((mask >> op) & 1, 0, string.concat("a banned opcode at ", vm.toString(k)));
            // the data of a PUSH is not code
            if (op >= 0x60 && op <= 0x7f) k += op - 0x5f;
        }
    }

    // --- fuzz ---

    /// For any intent with one field the fuzzer's: accepted means every rule
    /// holds, and the answer is its value and fee, its time and Gateway's digest.
    function testFuzz_judge_acceptedMeansEveryRuleHolds(GatewayIntentDecoder.Intent memory i, uint256 flips)
        public
        view
    {
        GatewayIntentDecoder.Intent memory good = _intent();
        uint256 broken = flips % 12;
        if (broken != 0) i.version = good.version;
        if (broken != 1) i.sourceDomain = good.sourceDomain;
        if (broken != 2) i.sourceContract = good.sourceContract;
        if (broken != 3) i.sourceDepositor = good.sourceDepositor;
        if (broken != 4) i.sourceSigner = good.sourceSigner;
        if (broken != 5) i.sourceToken = good.sourceToken;
        if (broken != 6) i.destinationDomain = good.destinationDomain;
        if (broken != 7) i.destinationContract = good.destinationContract;
        if (broken != 8) i.destinationToken = good.destinationToken;
        if (broken != 9) i.destinationRecipient = flips & 256 == 0 ? _w(ACCOUNT) : _w(recipient);
        if (broken != 10) i.destinationCaller = flips & 512 == 0 ? bytes32(0) : _w(ACCOUNT);
        if (broken != 11) i.maxFee = bound(i.maxFee, 0, CAP);
        i.value = bound(i.value, 0, 1e30);

        try decoder.judge(ACCOUNT, abi.encode(_config()), abi.encode(i)) returns (
            address token, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest
        ) {
            assertEq(i.version, 1, "version");
            assertEq(i.sourceDomain, ARC, "source domain");
            assertEq(i.sourceContract, _w(WALLET), "the wallet");
            assertEq(i.sourceDepositor, _w(ACCOUNT), "depositor");
            assertEq(i.sourceSigner, _w(ACCOUNT), "signer");
            assertEq(i.sourceToken, _w(ARC_USDC), "source token");
            assertEq(i.destinationDomain, BASE_SEPOLIA, "destination");
            assertEq(i.destinationContract, _w(MINTER), "minter");
            assertEq(i.destinationToken, _w(BASE_SEPOLIA_USDC), "destination token");
            assertTrue(i.destinationRecipient == _w(ACCOUNT) || i.destinationRecipient == _w(recipient), "recipient");
            assertTrue(i.destinationCaller == bytes32(0) || i.destinationCaller == _w(ACCOUNT), "caller");
            assertGt(i.value, 0, "value");
            assertLe(i.maxFee, CAP, "fee");
            assertGt(i.vouchUntil, 0, "an end");
            assertEq(token, ARC_USDC);
            assertEq(mostSold, i.value + i.maxFee);
            assertEq(validTo, i.vouchUntil);
            assertLe(notBefore, validTo);
            assertGe(uint256(notBefore) + LIFE, validTo);
            assertEq(digest, wallet.digestOf(i));
        } catch {}
    }

    /// For any amounts, fee, height, salt, end, recipient and caller within
    /// the rules: the digest is the one Gateway computes, the charge is the
    /// value and the fee cap.
    function testFuzz_theDigestIsGateways(
        uint256 height,
        uint256 fee,
        uint256 value,
        bytes32 salt,
        uint48 vouchUntil,
        bool toRecipient,
        bool callerIsAccount
    ) public view {
        GatewayIntentDecoder.Intent memory i = _intent();
        (i.maxBlockHeight, i.salt) = (height, salt);
        i.maxFee = bound(fee, 0, CAP);
        i.value = bound(value, 1, type(uint256).max - i.maxFee);
        i.vouchUntil = uint48(bound(vouchUntil, 1, type(uint48).max));
        if (toRecipient) i.destinationRecipient = _w(recipient);
        if (callerIsAccount) i.destinationCaller = _w(ACCOUNT);
        (address token, uint256 mostSold,, uint48 validTo, bytes32 digest) = _judge(i);
        assertEq(digest, wallet.digestOf(i));
        assertEq(token, ARC_USDC);
        assertEq(mostSold, i.value + i.maxFee);
        assertEq(validTo, i.vouchUntil);
    }

    /// Any call of sixty-eight bytes: allowed only as a deposit of a route's
    /// token above zero, and then answered as that call, uncharged.
    function testFuzz_aCallOfTheDepositsLengthIsADepositOrNothing(bytes4 selector, uint256 tokenWord, uint256 value)
        public
        view
    {
        if (tokenWord % 4 == 0) tokenWord = uint256(uint160(ARC_USDC));
        if (selector == bytes4(0) || uint8(selector[0]) % 2 == 0) selector = bytes4(0x47e7ef24);
        bytes memory call = abi.encodePacked(selector, tokenWord, value);
        try decoder.judge(ACCOUNT, abi.encode(_config()), call) returns (
            address token, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest
        ) {
            assertEq(selector, bytes4(0x47e7ef24));
            assertEq(tokenWord, uint256(uint160(ARC_USDC)));
            assertGt(value, 0);
            assertEq(token, ARC_USDC);
            assertEq(mostSold, 0);
            assertEq(notBefore, 0);
            assertEq(validTo, 0);
            assertEq(digest, VenueCalls.digest(0, call));
        } catch {}
    }
}

/// The decoder against Gateway's deployed wallet on Arc testnet: built for
/// it, and its digest of the design's vector equal to the wallet's own hash
/// (`getTypedDataHash`, whose argument is the intent's byte encoding).
/// Skipped without `FORK_ARC_TESTNET_RPC_URL`.
contract GatewayOnArcTest is Test {
    address internal constant WALLET = 0x0077777d7EBA4688BDeF3E311b846F25870A19B9;

    function test_theWalletOnArcHashesAsTheDecoder() public {
        string memory rpc = vm.envOr("FORK_ARC_TESTNET_RPC_URL", string(""));
        if (bytes(rpc).length == 0) {
            vm.skip(true);
            return;
        }
        vm.createSelectFork(rpc);
        assertEq(block.chainid, 5042002, "not Arc testnet");
        GatewayIntentDecoder decoder = GatewayIntentDecoder(deployed("GatewayIntentDecoder", abi.encode(WALLET)));
        assertEq(decoder.domain(), 26);

        GatewayIntentDecoder.Intent memory i = GatewayVector.intent();
        GatewayIntentDecoder.Config memory c;
        c.maxLife = 1 hours;
        c.routes = new GatewayIntentDecoder.Route[](1);
        c.routes[0] = GatewayIntentDecoder.Route(
            GatewayVector.ARC_USDC,
            GatewayVector.BASE_SEPOLIA,
            GatewayVector.MINTER,
            GatewayVector.BASE_SEPOLIA_USDC,
            address(0),
            i.maxFee
        );
        assertTrue(decoder.checkConfig(abi.encode(c)), "the wallet supports the token");
        (,,,, bytes32 digest) = decoder.judge(GatewayVector.ACCOUNT, abi.encode(c), abi.encode(i));
        // the intent's bytes as the wallet reads them: magic, height, fee, the spec's length and the spec
        bytes memory spec = bytes.concat(
            abi.encodePacked(bytes4(0xca85def7), i.version, i.sourceDomain, i.destinationDomain),
            abi.encodePacked(i.sourceContract, i.destinationContract, i.sourceToken, i.destinationToken),
            abi.encodePacked(i.sourceDepositor, i.destinationRecipient, i.sourceSigner, i.destinationCaller),
            abi.encodePacked(i.value, i.salt, uint32(0))
        );
        bytes memory intent =
            abi.encodePacked(bytes4(0x070afbc2), i.maxBlockHeight, i.maxFee, uint32(spec.length), spec);
        (bool ok, bytes memory answer) = WALLET.staticcall(abi.encodeWithSignature("getTypedDataHash(bytes)", intent));
        assertTrue(ok && answer.length == 32, "the wallet answers getTypedDataHash");
        bytes32 structHash = abi.decode(answer, (bytes32));
        assertEq(digest, keccak256(abi.encodePacked(hex"1901", decoder.DOMAIN_SEPARATOR(), structHash)));
        (, bytes memory used) =
            WALLET.staticcall(abi.encodeWithSignature("isTransferSpecHashUsed(bytes32)", keccak256(spec)));
        assertEq(used.length, 32, "the wallet answers isTransferSpecHashUsed");
    }
}
