// This package contains no signer: it only says where the real one comes from.
throw new Error(
  "hw-signer is not distributed through npm. It is a Rust crate of agent-keys " +
  "(https://github.com/postcryptum-research/agent-keys), on crates.io as hw-signer."
);
