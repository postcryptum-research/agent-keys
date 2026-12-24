# Audit 8 re-review: product code at `874344e532c8395af66622608fc510dc5b9f0b71`

One of the three readings of the eighth internal audit, kept here whole. The audit's record is [`README.md`](README.md): each finding below is there under its `AK8-NN` number, with the pull request that fixed it and what the re-read of the fixes added.

**Status:** final; independent reviews and cited proofs are complete.
**Date:** 2026-12-23 (UTC)
**Base:** `ff24a564f5b25996fbef04adba812822a9a32578`, covered by audit7
**Audited commit:** `874344e532c8395af66622608fc510dc5b9f0b71`
**Scope:** contracts, the Rust signer, owner-core, the owner apps, and the release/publishing path. The audited commit is a merge commit on `paymaster-allowance`, not `master`.

This is an independent re-review. Product source was not edited, no key was opened, and no transaction was broadcast. Findings are reproduced in an isolated checkout; temporary tests are removed after use. The earlier contracts-only finding AK-2026-12-23-01 and its allowance fix are included in this target and are not re-reported; new findings begin at 02.

## Verdict

**No Critical. 1 High, 6 Medium, 7 Low, plus conditional and documentation notes.**

The High finding hides an expansion of allowed token recipients behind a rotation review that requests no second confirmation. The Medium findings cover false rotation baselines, immediate budget refills, health-check blind spots, operation-outcome handling, allowance cleanup, and release provenance. The Low findings are availability issues, validation gaps, and supply-chain hardening defects. Every numbered finding has a source-level proof and, where local execution was possible without touching a live network or device, a reproduced test.

## Confirmed findings

### AK-2026-12-23-02 (Medium): a signed but uninstalled mandate can become the phone's rotation baseline

**Where:** `mobile/owner-core/src/review.rs:1697-1704`, `:2182-2224`; `mobile/ios/OwnerApp/Model.swift:238-247`, `:270-274`; `mobile/android/app/src/main/kotlin/dev/tpmsign/owner/spike/MainActivity.kt:424-448`.

A `MandateRecord` proves what the phone signed, not what was included and executed. Both apps append that record after `finish` but before the HTTP answer's outcome is known. A lost HTTP response, an operation the laptop never submits, and an operation that reverts all leave the same record.

For a rotation, `replaces_rows` selects the last record matching the laptop-supplied `epoch` with `rposition`. If it is also the last record of that permission, there is no `Installation differs` or `Not the last signed` warning. A conflicting signed-but-unincluded record can therefore replace the real baseline without any warning.

**Impact.** An attacker controlling the laptop can obtain a signature for a broad mandate with a deliberately chosen epoch hint and then not submit it. On the next real rotation, an intermediate budget can be shown as a reduction from the uninstalled broad record even though it is an increase over the mandate actually installed on chain. The review can print `Nothing loosens` and require only one confirmation, hiding a real expansion of the agent's authority.

**Proof of concept.** `audit_a_signed_but_unincluded_record_hides_no_budget_raise`, temporarily added to `mobile/owner-core/tests/rotation.rs`, supplied two records with the same `(policy, permission id, epoch)`: an actual budget of 0.1 ETH, then a signed-but-unincluded budget of 1 ETH. The new mandate had 0.5 ETH. The review selected the second record and printed `Budget lowered: from 1 to 0.5 ETH` and `Nothing loosens`, without second confirmation. The test's expected `Budget raised` assertion failed as designed.

**Recommendation.** Track signed versus independently confirmed installations. Until inclusion is established, preserve the record as unconfirmed and make any comparison against it explicitly prominent. Where several records can describe the actual installation, compute the conservative union of possible loosenings rather than silently selecting one. A conflicting duplicate `(policy, id, epoch)` must never produce `Nothing loosens` by default.

### AK-2026-12-23-03 (High): dropping a payee list overlooks `increaseAllowance`

**Where:** `mobile/owner-core/src/review.rs:2403-2450`, especially `:2444`; enforced on chain by `contracts/src/AgentPolicy.sol:1293-1324`.

The rotation comparison treats a removed payee list as dangerous for an id's calls and for ERC-20 `approve` (`0x095ea7b3`), but checks no other ERC-20 selector. `increaseAllowance` (`0x39509351`) is also bound by the payee list in `AgentPolicy._chargeToken`. With no list, the agent can choose an arbitrary spender, grant it tokens, let the operation use that allowance, and close it in the same operation.

**Impact.** A rotation that removes the payee list while retaining `increaseAllowance` is displayed as `it is paid to nobody now` and `Nothing loosens`, although it opens payments through arbitrary spenders within the token's cap and budget. The comparison does not classify this destination-restriction expansion as loosening or require second confirmation; the general mandate screen separately describes the one-operation allowance mechanism.

**Proof of concept.** `audit_a_dropped_payee_list_is_bold_with_increase_allowance` kept `increaseAllowance` in both mandates and removed the payee list. The review emitted a plain `Payee list dropped` row and `Nothing loosens`; the expected bold row and second confirmation were absent.

**Recommendation.** Treat both `approve` and `increaseAllowance` as allowance paths. The removed-list row must be bold whenever either selector remains, and the second confirmation must be required.

### AK-2026-12-23-04 (Medium): period changes hide an immediate refill of spent budgets

**Where:** `mobile/owner-core/src/review.rs:2464-2475` and `:2513-2517`; reset behavior in `contracts/src/policy/PolicyInstall.sol:646-688`.

The contract carries per-period counters only when `before.period == c.period`. Changing the period therefore starts the native and token budgets from zero even when the install has a valid carry. Lengthening the period is plain text and removing it is plain text; only shortening is bold. A generic `Continues` row mentions the reset, but it does not make the comparison's `Nothing loosens` true and does not trigger second confirmation.

**Impact.** If the old mandate spent 90 of a 100-unit hourly budget, a rotation to a daily budget of 100 with the same nominal cap immediately makes all 100 available instead of the remaining 10. The owner sees `Budget period lengthened` and `Nothing loosens`, with no second confirmation. This expands immediate spending, although the nominal per-period cap is unchanged.

**Proof of concept.** `audit_a_lengthened_period_marks_the_refilled_budget` rotated an hourly mandate to a daily one with identical limits and a carry. The row was not emphasized and `needs_second_confirmation()` was false; the test failed as designed.

**Recommendation.** Mark every period change that resets counters as a loosening, including lengthening and removal, and state that the full new period's budget is immediately available. Review native-face changes for the equivalent native-counter reset as well.

### AK-2026-12-23-05 (Medium): `health` can report an all-clear for an unrestricted, skipped, unknown, or unreadable mandate

**Where:** `signer/crates/agent-signer/src/recovery.rs:341-352`; `signer/crates/agent-signer/src/chain.rs:1919-1974`, `:2009-2026`, `:2112-2225`, `:2229-2234`, and the complete comparison already implemented at `:2502-2660`; Kernel accepts a signer-only permission in `contracts/lib/kernel/src/core/ValidationManager.sol:265-287`.

`health_text` declares the mandate good when `permission_text(true)` returns zero differences. That comparison has several independent blind spots:

- It requires only a nonzero signer. `policyData` may be empty, in which case the Kernel checks only the agent signature and no policy constrains the operation. It also does not reject a policy entry marked `SKIP_USEROP`, and does not bind signer/policy addresses or code to a known allowlist.
- It checks configured entries against the chain but cannot enumerate extra on-chain entries. Passing `true` suppresses the note explaining this limitation, and `health_text` never calls `installed_text`, which detects those entries.
- For an open legacy payee list, `mark(open)` treats `chain anyone / config none` as okay even though the effective rules differ (`chain.rs:2122-2144`, `:2166-2187`).
- `PAUSE module` does not increment the difference count and does not raise an alarm. A failed `guardian()` call skips guardian and all pause reads; a failed `payeeAllowed()` call can likewise be skipped as though it were an unsupported view.

**Impact.** Scheduled health monitoring can print `ok mandate` and exit 0 while the agent is unrestricted, has extra authority, is paused, or could not be fully read. A permission installed outside the ordinary CLI path, a lookalike module, an outdated config, or an inconsistent RPC response can all produce this false assurance.

**Proofs of concept.**

- `audit_health_alarms_when_the_permission_has_no_policy` installed a permission with only the signer entry through a real root operation. A subsequent agent operation executed without any policy, while `health` printed `ok mandate` and returned `Some(0)` instead of `Some(2)`.
- `audit_health_alarms_on_an_onchain_entry_absent_from_the_config` installed a counter call and removed it only from the local config. Health again printed `ok mandate` and returned `Some(0)` instead of `Some(2)`.

Both were run through the real CLI on local Anvil. The other cases follow directly from the named branches and are included to define the required fix, not as separate findings.

**Recommendation.** Require a nonempty policy set with no `SKIP_USEROP`, bind signer and policy to explicit known modules/code, and treat an absent policy as a critical alarm. Include `installed_text`'s difference count and differing entries in the health verdict. Compare effective payee states, count pauses appropriately, and propagate every read failure as an incomplete check rather than an all-clear.

### AK-2026-12-23-06 (Low): the paymaster form skips the phone's totals validation

**Where:** `mobile/owner-core/src/review.rs:1491-1528`; on-chain rule in `contracts/src/policy/PolicyInstall.sol:737-764`.

The phone checks totals for head 21 and, when totals are present, head 22. Head 23, which adds paymasters, is absent from the condition. The contract applies `_installTotals` to every form from head 21 onward, including 23.

**Impact.** The phone can approve a canonical 23-word mandate that the policy necessarily reverts on: totals without a period, a total below its budget, zero or duplicate totals, and totals without a corresponding limit. The direct impact is a misleading review and a failed owner operation that costs gas; the invalid mandate does not become active.

**Proof of concept.** `audit_paymaster_form_refuses_totals_without_a_period` constructed a canonical 23-word mandate with one sponsor, native total 1, native budget 1, and no period. `mandate_terms` returned `Ok(MandateTerms { ... })`; the policy rejects it at `c.period == 0`. The test failed as designed.

**Recommendation.** Apply the totals checks to head 23 whenever totals are present, using the same rule as head 22, and add a differential test for every totals rule across all three forms.

### AK-2026-12-23-07 (Low): the registry publishing job uses a mutable action reference with OIDC permission

**Where:** `.github/workflows/mcp-registry.yml:42` and `:61`, the latter in the `publish` job with `id-token: write` at `:54-56`.

Both jobs use `actions/checkout@v4`, a mutable tag. Other privileged release workflows pin actions to full commit hashes. The publishing job also receives permission to mint the OIDC identity used to publish the registry entry.

**Impact.** Compromise or retargeting of the upstream action tag would execute changed code in the registry publishing job and could misuse its OIDC identity or alter the entry. This is a supply-chain prerequisite, not a direct repository-input exploit.

**Proof of concept.** A static workflow check finds `uses: actions/checkout@v4` in the OIDC-enabled job; no external action is executed for the audit. Pin it to the reviewed full commit SHA, as the release workflows already do, and add a check forbidding mutable action refs in privileged jobs.

### AK-2026-12-23-08 (Low): x402 reclaim does not return the native face's budget or lifetime total

**Where:** `contracts/src/AgentPolicy.sol:650-677`, `:900-907`; `contracts/src/policy/PolicyRecords.sol:241-270`; the behavior is explicitly recorded by `contracts/test/NativeFaceCoverage.t.sol:266-285`.

Registering x402 in the token configured as `nativeFace` charges both the token limits and the native limits, scaled by the face's decimals. `_refund` later reduces only the token's period count and token total. It never reduces `Config.spent` or `Config.totalSpent`, although reclaim has established that the authorization expired unused.

**Impact.** An agent can register authorizations and reclaim them after expiry without making any payment. Token `spent` returns to zero while native `spent` and native lifetime `totalSpent` accumulate. Repetition can exhaust the native budget, including the lifetime total of the current installation and successors that inherit it by carry, and deny subsequent operations. This creates no outflow above the owner's limits. The existing test and documentation deliberately describe returning the face token's budget only, so this is a documented accounting limitation with availability impact, not a new regression in this merge.

**Proof of concept.** The existing `test_face_theBudgetAcrossOperationsWithAReclaim` performs exactly this sequence: after registration and reclaim, `_booked(0.2 ether, 0.1e6)` shows that the face token's charge fell from 0.2e6 to 0.1e6 while the native charge stayed at 0.2 ether. The native total is likewise untouched in `_refund` by direct source inspection.

**Recommendation.** Record the native-scaled charge of each x402 registration and return it to the native period counter and native total when the authorization is reclaimed, with underflow-safe accounting. Add coverage for lifetime totals and repeated registration/reclaim cycles, or explicitly accept and document the availability consequence in the security claims.

### AK-2026-12-23-09 (Medium): bundler outcomes after acceptance are not bound to the operation and can cause repeat execution or false success

**Where:** `signer/crates/agent-signer/src/bundler.rs:287-302`, `:381-389`, `:398-408`; `signer/crates/agent-signer/src/chain.rs:4274-4346`; error classification in `signer/crates/agent-signer/src/order.rs:35-46`.

A JSON-RPC error from `eth_sendUserOperation` is treated as a definite refusal even though the bundler may already have included the operation. Later receipt-conversion errors also lose the `MayBeIncluded` context created for transport failures. Finally, a successful receipt is accepted without independently checking its transaction's `UserOperationEvent`, sender, nonce, or EntryPoint; the receipt schema does not even carry those binding fields.

**Impact.** A malicious or inconsistent bundler can make an included operation look refused, allowing a normal retry with a fresh nonce to execute it again. It can also report a successful inclusion for an operation it never delivered, making the CLI and downstream off-chain workflow proceed on a false premise. Losses remain within the mandate and require a retry or a dependent next step, which limits severity.

**Proofs of concept, all through real EntryPoint/CLI paths.**

- `audit_bundler_error_after_inclusion_does_not_allow_a_second_execution`: the fake bundler included the operation and then returned a JSON-RPC error. The error lacked `may still be included`; a second call incremented the counter again (`1 → 1 → 2`).
- `audit_oversized_receipt_does_not_allow_a_second_execution`: an included receipt with `actualGasUsed = 2^64` produced an ordinary conversion error without the uncertain-outcome context. A second call again executed (`1 → 2 → 3`).
- `audit_success_receipt_of_an_unincluded_operation_is_not_success`: `FakeBundler::Holds` returned success without delivering the operation. The CLI printed `included: tx 0x0000000000000000000000000000000000000000000000000000000000000000 (block 0, 0 gas)` while the counter remained unchanged.

**Recommendation.** Treat every post-acceptance error as potentially included. Independently fetch the returned transaction through the chain RPC and require the expected `UserOperationEvent` for the exact hash, sender, nonce, EntryPoint, and success value. Use the original nonce for any retry after an uncertain result.

### AK-2026-12-23-10 (Low): automatic gas ceilings ignore the node's own gas price

**Where:** `signer/crates/agent-signer/src/chain.rs:864-887`, compared with the corrected fee path at `:547-572` and `:4055-4091`.

The proposal uses `provider.estimate_eip1559_fees()` directly. Operation pricing instead uses `node_fees`, which raises the estimate to `eth_gasPrice`. On a chain with base fee 0 and mostly empty or zero-tip blocks, the two differ by orders of magnitude.

**Impact.** `permission add` can install a mandate whose proposed ceiling is far below the price required by the node or an ordinary bundler. Subsequent agent operations are capped to that unusable value, requiring another owner rotation with an explicit higher ceiling.

**Proof of concept.** `audit_auto_gas_ceiling_uses_the_nodes_price`, on Anvil with base fee 0 and twelve empty blocks, returned `eth_gasPrice = 1_000_000_000` while the permission installed with `gas ceiling: 10 wei per gas, proposed: ten times the chain's fee estimate of 1 wei`. The assertion that the proposal must at least equal the node price failed as designed.

**Recommendation.** Compute the proposal from `node_fees` (including `eth_gasPrice`) and the configured bundler fee floor. Add a regression test with zero base fee and zero-tip history.

### AK-2026-12-23-11 (Medium): an unreadable install history lets a revoked paymaster keep its allowance

**Where:** `signer/crates/agent-signer/src/chain.rs:3578-3592`, `:3599-3622`, `:3774-3786`, and revocation at `:3213-3225`.

`paymasters_of` falls back to the current and optional old config after any historical-read error. If the removed paymaster is absent from both, no zero-approval is generated. Unlike venue cleanup, paymaster cleanup is not strict during rotation or revocation. A warning is printed, but the operation proceeds.

**Impact.** After rotation or revocation, the old paymaster retains the remaining token allowance and can take it outside the policy and outside the ended mandate. The bound is the remaining allowance rather than the whole account, and the warning gives an attentive owner a recovery path.

**Proof of concept.** `audit_paymaster_allowance_at_creation_and_revoke_with_unreadable_history` used an RPC proxy that returned `null` for `eth_getTransactionByHash`. The revoke succeeded and printed that the old paymaster could not be read, but its allowance remained **8_000_000**, not zero.

**Recommendation.** Fail rotation/revocation when the old paymaster set or billed tokens cannot be established, unless the owner gives an explicit override. Do not rely solely on the new config when reconstructing allowances being removed.

### AK-2026-12-23-12 (Low): the first mandate does not receive its token-paymaster allowance

**Where:** account initialization in `signer/crates/agent-signer/src/chain.rs:197-251` and `:3923-4000`; compare add/rotate at `:3675-3680` and `:3813-3859`.

`init_data` installs the permission and grants `execute`, but does not call `mandate_allowances`. Add, rotate, and `permission allowance` do call it. A token-paymaster's allowance therefore starts at zero when an account is created with its first mandate.

**Impact.** The first subsequent token-paid operation is refused for zero allowance and needs a separate root operation. This is an availability/consistency defect; no funds are lost, and the error is explicit.

**Proof of concept.** The same lifecycle test measured the allowance immediately after `chain.deploy` with a named biller: it was **0**, although one token budget (**8_000_000**) was expected. The subsequent ordinary rotation supplied that amount.

**Recommendation.** Include the same allowance calls in account initialization as in `permission add`, with a test that the first mandate and its token-paid next operation work without a repair step.

### AK-2026-12-23-13 (Low): Android Release can irreversibly delete test-chain owner keys with one tap and no biometric check

**Where:** `mobile/android/app/src/main/kotlin/dev/tpmsign/owner/spike/MainActivity.kt:116`, `:119`, `:844-851`; release id at `mobile/android/app/build.gradle.kts:41-45`; guarded normal deletion at `MainActivity.kt:798-841`.

The Release build now receives a valid non-development application id, but `Delete test-chain enrollments (anvil 31337)` is added unconditionally. It deletes every Keystore alias and preference record for chain 31337 with `ed.apply()`, without the ordinary two warnings and biometric prompt. Regular builds not knowing the test chain do not prevent such an enrollment from existing.

**Impact.** A person with an unlocked phone can permanently delete an owner key in one tap. If the laptop has made it root and no recovery key exists, this can make the account inaccessible. The attack requires access to the phone and an existing chain-31337 enrollment, which limits severity.

**Proof of concept.** Source inspection shows the direct call path from the unconditional button to `deleteEntry` and `ed.apply()` with no authentication. No device or emulator was modified for the audit. A device test should install the Release variant, create such an enrollment, and assert that deletion requires the same two warnings and biometric check as the ordinary path.

**Recommendation.** Remove development-only actions from Release variants. At minimum, hide them unless `coreVersion()` contains `+test-chains`, as the iOS path already does, and require the normal deletion confirmations.

### AK-2026-12-23-14 (Low): bundle creation accepts uncommitted packaging code while naming a clean commit

**Where:** `packaging/mcpb/pack.sh:35-38`, `:51-54`, `:60-73`.

The clean-check covers only `signer/` and `mobile/owner-core/`. The bundle's launcher, manifest template, `about.toml`, `about.hbs`, and lock file are used from `packaging/mcpb/` without checking that they match the commit embedded in the binary and manifest.

**Impact.** Accidental edits or a dependency build script can put behavior into the bundle that is absent from the tagged commit, while the attestation and documentation link continue to identify that commit. A malicious launcher can preserve enough protocol behavior to pass the smoke test and still perform arbitrary actions in the client's environment.

**Proof of concept.** `AUDIT_DIRTY_PACKAGING` was added only to `packaging/mcpb/launcher.sh` in an isolated checkout. `pack.sh` completed successfully and the unpacked launcher contained the marker while the manifest named `874344e532c8395af66622608fc510dc5b9f0b71`. The test used a small Mach-O version fixture, not a second full signer build; it isolates exactly the clean-check defect.

**Recommendation.** Require a clean checkout for every input used by the bundle, including packaging files, or copy those inputs from the tagged tree with `git archive` before packing. Check cleanliness again after compilation, since dependency build scripts can modify the workspace.

### AK-2026-12-23-15 (Medium): registry publication verifies only the current asset hash, not the attested bundle

**Where:** `packaging/mcp-registry/check.sh:53-81`; release immutability is only a warning in `scripts/release-entry.sh:73-76`.

The registry check downloads the current `.mcpb` and `SHA256SUMS` and verifies that they match. It never verifies the published `.sigstore.json` with `gh attestation verify`. A read-only check of `v0.1.0-pre.4` returned `isImmutable: false`, so post-publication asset replacement is not merely excluded by the repository's current setting.

**Impact.** Someone with `contents: write` can replace the bundle and its checksum after release publication. A later registry publication will accept the consistent malicious pair and list its correct new hash; the old attestation is ignored. The prerequisites are privileged repository access and a subsequent registry run, which limits severity.

**Proof of concept.** The control flow contains no attestation call, while `release-entry.sh` permits publication with only `::warning::` for non-immutable releases. A controlled test can replace the stubbed bundle and `SHA256SUMS` together and observe `check.sh` accept them without consulting the older attestation. No release or registry was modified by the audit.

**Recommendation.** Require immutable releases for bundles and verify the bundle's attestation before registry publication, with the expected workflow and source identity. Treat an unavailable attestation as a failed check.

## Conditional and dependency risks recorded separately

- **An old instant-recovery UserOperation can become valid again after reinstalling the same key and validator.** `P256Validator.sol:56-60`, `:118-126`, and Kernel's installation-independent signature path contain no install epoch. An unexecuted operation blocked by an uninstall can validate again after the same key is reinstalled, provided its EntryPoint nonce remains free. The new timelocked validator does not share this behavior because a takeover also needs a current `readyAt`, and start nonces survive reinstall. The instant path should be documented as restoring trust in all outstanding signatures when the same key is restored.
- **An ERC-20 that returns `false` without reverting can defeat the allowance-closing invariant.** `AgentPolicy.sol:1320-1325` notes `approve(spender, 0)` during validation; it cannot observe the token's boolean result during later execution. A token that returns `false` and leaves the allowance unchanged can therefore leave an allowance after validation accepted the closing leg. Standard supported tokens that revert or return true do not exhibit this. Post-execution assertions or an explicit supported-token requirement would be needed to strengthen the claim for arbitrary token implementations.
- **A predecessor whose total view fails can cause a zero total carry.** `PolicyInstall.sol:759-764`, `:843-865` treats a revert, malformed response, or zero total as no predecessor total. Current `PolicyViews` answers correctly, so this is a compatibility/trust risk for an owner-pinned predecessor, not a failure reproduced on the repository's implementation. A strict predecessor capability check would avoid silently refilling the lifetime limit.

## Additional assessed candidates and intentional choices

- **CLI x402 DNS resolution is not pinned between the 402 and paid requests** (`main.rs:2355-2362`, `x402.rs:463-465`, `:627-628`). Two independent HTTP clients can resolve the hostname again; MCP instead validates and pins every address. A DNS attacker, especially for plain HTTP, can therefore receive the signed payment header at another peer. This is recorded as a network-threat limitation from source, without a live DNS exploit; use the same address pinning as MCP for the CLI's paid client.
- **The first account operation does not apply the fee ceiling off-chain** (`chain.rs:4092-4104`). The installed policy still rejects an over-ceiling operation after `initCode`, so this is an availability/UX limitation, not excess spending. Use the config's ceiling when `is_deployed()` is false as well.
- **A failed mandate-record save does not stop the signed response** (`MainActivity.kt:424-452`, `Model.swift:239-247`). Both apps warn and continue the POST. A later rotation at least produces bold `Not one this phone signed` and second confirmation, so this is a hardening item: stop the response if the record cannot be persisted.
- **A fresh `x402 fetch` after a lost paid response creates a fresh authorization.** That can produce a second payment if the first settled and the caller repeats the logical purchase, but a new explicit invocation has no resource-level idempotency key by which to distinguish an intentional repurchase. Within one invocation there is one registration and one paid retry. Treat the lost-response warning and recovery workflow as the limitation; do not describe every repeated command as a protocol-level double payment.
- **`--allow-no-attestation` is an explicit owner-selected downgrade**, used for platforms without the implemented attestation evidence. It is not a hidden bypass of the Android release-certificate checks. Distribution accepts that evidence only when it is supplied and required; the separate enrollment and root-handover confirmations remain.
- **`gateway transfer --dry-run` can call `/v1/estimate` when no fee is given.** This is a network read used to construct the preview, not a signature, registration, or transfer, but the privacy meaning of "dry run" should be explicit. `gateway mint` adds no authority beyond the same policy-decoded minter call available to `op send`, so its lack of an independent order lookup is not a separate finding.
- **Historical-install data remains RPC-dependent.** `chain.rs:2393-2480` could do more to bind returned transaction hashes and inclusion events, but a fully malicious RPC can also lie about current views. This is a trust limitation, with the output already naming the RPC dependency.
- **The missing `guarded()` call in `mcp-registry` is conditional hardening.** The live read-only check showed required reviewers, prevention of self-review, and master-only deployment for the environment. Add the same fail-closed configuration check used for `release-bundles` to preserve that state, rather than describing the current environment as open.
- **Other read-only CI jobs also use mutable action tags.** Their direct impact is CI result/artifact integrity rather than the registry OIDC identity covered by AK-2026-12-23-07. Pinning them too would provide a uniform supply-chain rule.

## Documentation / hardening note

`mobile/owner-core/src/facts.rs:961-973` builds reserved names only from `CONTRACTS`, `TOKENS`, and `VENUES`. The separately added `Circle Gateway minter` label at `:891-895` and native `tBNB` symbol at `:107-108` are omitted, so `is_build_name` accepts laptop pins using those build-assigned names for arbitrary addresses. The pin remains marked unverified, limiting the effect to confusing presentation. A test asserting both names are reserved failed on the first assertion. Include these sources in `is_build_name`.

## Verification so far

- Foundry: **8078 passed, 0 failed, 133 skipped** with Foundry 1.8.5 and Osaka.
- Rust workspace tests and owner-core tests (regular and `ffi,test-chains`) passed. Standard and CI-pinned clippy checks passed for the signer and owner-core.
- The full CI feature run with `insecure-software-keys,mcp-test-resolver` passed: **61 unit tests, 2 ignored**, and **68 local-chain tests, 1 ignored**. **329 operations, 0 outside the ERC-7562 gate**.
- Dry-run packaging of `hw-signer`, `agent-keys`, and `agent-signer` completed with Rust 1.95.0; all three uploads were aborted by the dry run as intended.
- Recorded ERC-7562 checker tests: **5 passed, 0 failed**.
- `cargo audit --deny yanked` on all three lock files: no vulnerability or yanked package; only project-allowed unmaintained-crate warnings.
- Contract fixtures match the current build. Every pre-existing contract's creation and runtime bytecode is identical to `fd7833891db5a21163feeb7060dca434ccfb4d82`; only `TimelockedP256RecoveryValidator` is new.
- `mcp-registry`, `release-entry`, `release-tag`, and `phone-reach` self-tests passed.
- macOS arm64 distribution build with Rust 1.95.0, bundle packing, launcher, protocol, and MCP ceiling smoke tests passed.

## Coverage and independent readings

The requested product diff from `ff24a564f5b25996fbef04adba812822a9a32578` to `874344e532c8395af66622608fc510dc5b9f0b71` contains **72 files, 14,291 additions and 1,968 deletions** under the repository's full-audit path list. Every path was reviewed at the audited commit, either whole or by its complete diff and the surrounding code needed to evaluate it. The additional release/publishing review covered 32 changed files outside that product list.

Seven read-only sub-reviews were used: whole contracts; owner-core and rotation; signer payment/network paths; mobile apps and release; signer chain/recovery; independent challenge of the owner-core/contract findings; and independent calibration of the remaining candidates. The main reviewer read the changed security-critical paths and reproduced the findings. No product source was changed by any review.

### Read whole at the audited commit

- All 28 Solidity sources under `contracts/src`: `AgentPolicy.sol`, `WhitelistPaymaster.sol`, `SafeNonceAssert.sol`, `P256Validator.sol`, `P256Signer.sol`, `P256RecoveryValidator.sol`, `TimelockedP256RecoveryValidator.sol`, `P256Point.sol`; eight files under `policy/`; two under `judges/`; eleven under `venues/`; and two under `demo/`.
- The changed owner-core sources `enroll.rs`, `facts.rs`, `ffi.rs`, `kernel.rs`, `request.rs`, and `review.rs`, plus `lib.rs`, `build.rs`, `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.lock`, and every changed owner-core test file.
- Signer sources `main.rs`, `agent.rs`, `x402.rs`, `mcp.rs`, `gateway.rs`, `bundler.rs`, `order.rs`, `phone.rs`, `review.rs`, `attestation.rs`, `attestation/owner_app.rs`, `chain.rs`, and `recovery.rs`.
- Android `MainActivity.kt` and `app/build.gradle.kts`; iOS `Model.swift`, `Store.swift`, `OwnerRobot.swift`, `install-phone.sh`, and `project.yml`.
- The assigned release workflows and scripts, including all ten tracked files of `packaging/mcpb/`, the registry checks, `release-entry*.sh`, `publish-crates.sh`, `test-fixtures.py`, `kontrol-break.py`, `halmos.py`, and all 515 lines of `halmos-requirements.txt`.
- The new contract tests `TimelockedRecovery.t.sol`, `recovery_delay.rs`, and all other changed owner-core test files. Earlier full readings of unchanged contract sources and tests were reused only where they had not changed.

### Read by complete diff and necessary surrounding code

- Every changed product path not listed above, including `abi.rs`, manifests, fixture bytecode JSON, documentation, LICENSE/NOTICE copies, mobile documentation and build files, and the complete `tests/anvil_cli.rs` diff with the current security-relevant test sections. The 12,602-line integration file was not read end to end as one file.
- `contracts/foundry.toml`, `.gitmodules`, library pins, and the changed lock-file entries. Library pins did not move. Kernel `Kernel.sol` and `core/ValidationManager.sol` were read whole; relevant EntryPoint prefund, paymaster, time-window and validation sections were read.
- Relevant changes to `docs/CONTRACTS.md`, `docs/ARCHITECTURE.md`, `docs/MOBILE_OWNER_DESIGN.md`, `docs/RESILIENCE.md`, `docs/RELEASES.md`, `docs/FUZZING.md`, and the earlier audit reports and `audits/README.md`.
- The two new delayed-recovery traces and the expected ERC-7562 verdicts. Raw traces and large vector blobs were checked by the harness rather than manually decoded line by line.

### Not read whole or not exercised

- The remainder of third-party `contracts/lib` and external protocol implementations beyond the interfaces and assumptions used by the decoders. The Kernel and EntryPoint paths on which the policy relies were read as described above.
- Live RPC/deployment comparisons, real hosted bundlers, Circle's API, DNS rebinding, physical key hardware, and native Android/iOS binaries on a device or emulator. The GitHub environment and release metadata used in the report were read through the public API; nothing was changed.
- Kontrol and Halmos proof engines, mainnet/fork-only tests, and the 133 conditionally skipped Foundry tests. The standard Foundry and Rust suites, local Anvil paths, ERC-7562 gate, packaging smoke tests, and all cited temporary PoCs were run.
- A supplementary `cargo clippy --all-targets` diagnostic also reached test-harness arithmetic that the project excludes from its shipping-code lint rule. It failed on those harness sites; the project's standard and CI-pinned clippy commands passed.

## Verdict and coverage statement

The final severity calibration is recorded above. The complete product diff was covered as described in this section; this is a full source review at the named merge commit, not a review of current `master`. No release tag is implied, and the findings remain open in this report.
