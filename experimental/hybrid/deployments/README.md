# The hybrid experiment's deployments

Where the experiment's modules are deployed on a test network, one file per
chain, written by [`script/DeployHybrid.s.sol`](../script/DeployHybrid.s.sol):
the owner's and the recovery's validators over ML-DSA-65
(`hybridValidatorMlDsa65`, `hybridRecoveryValidatorMlDsa65`), the agent's
signer over the hash-based scheme (`hybridSignerLeanSphincs`), the two checks
and the ML-DSA-65 verifier.

**An experiment's deployment, not the product's.** No regular build of a tool
installs these modules: only the CLI's `hybrid-experimental` build reads
them, from a deployments file that names them. They are not audited, and the
project's own deployments (`contracts/deployments/`) do not list them.
