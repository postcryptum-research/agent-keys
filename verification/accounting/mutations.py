#!/usr/bin/env python3
"""Each rule of the model, broken alone.

A mutation changes one rule of Accounting/Model.lean in a scratch copy of the project and
builds the copy. It counts where the build fails inside the declaration named here while
the model itself still compiles: the proof rests on the rule, and is not true of anything.
The copy without a change is built first and has to pass.

    ./mutations.py            every mutation
    ./mutations.py NAME ...   the ones named
"""
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
MODEL = "Accounting/Model.lean"

# name, the property it is the break of, the rule's text, the text in its place,
# the file and the declaration where the build has to fail
MUTATIONS = [
    ("budget-off-by-one", "P1",
     "(s.count a).cur (s.cfg.mark op.window) + op.metered a ≤ l.budget ∧",
     "(s.count a).cur (s.cfg.mark op.window) + op.metered a ≤ l.budget + 1 ∧",
     "Accounting/Bounds.lean", "bounded_charge"),
    ("native-budget-off-by-one", "P1",
     "s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg ≤ s.cfg.budgetN ∧",
     "s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg ≤ s.cfg.budgetN + 1 ∧",
     "Accounting/Bounds.lean", "bounded_charge"),
    ("carried-count-not-cut", "P1",
     "| some l => if c.period = p.cfg.period then ⟨min (p.count a).spent l.budget, (p.count a).seen⟩ else ⟨0, 0⟩",
     "| some l => if c.period = p.cfg.period then ⟨(p.count a).spent, (p.count a).seen⟩ else ⟨0, 0⟩",
     "Accounting/Bounds.lean", "bounded_carry"),
    ("total-off-by-one", "P2",
     "(l.total = 0 ∨ s.totalSpent a + op.metered a ≤ l.total)",
     "(l.total = 0 ∨ s.totalSpent a + op.metered a ≤ l.total + 1)",
     "Accounting/Bounds.lean", "bounded_charge"),
    ("native-total-off-by-one", "P2",
     "(s.cfg.totalN = 0 ∨ s.totalSpentN + op.chargeN s.cfg ≤ s.cfg.totalN) ∧",
     "(s.cfg.totalN = 0 ∨ s.totalSpentN + op.chargeN s.cfg ≤ s.cfg.totalN + 1) ∧",
     "Accounting/Bounds.lean", "bounded_charge"),
    ("carried-total-not-cut", "P2",
     "if c.total a ≠ 0 ∧ p.cfg.total a ≠ 0 then min (p.totalSpent a) (c.total a) else 0 }",
     "if c.total a ≠ 0 ∧ p.cfg.total a ≠ 0 then p.totalSpent a else 0 }",
     "Accounting/Bounds.lean", "bounded_carry"),
    ("refused-moves-the-epoch", "P3",
     "def next (s : State) (a : Action) : State := (step s a).getD s",
     "def next (s : State) (a : Action) : State := (step s a).getD { s with epoch := s.epoch + 1 }",
     "Accounting/Accepted.lean", "refused_changes_nothing"),
    ("refund-not-scaled", "P4",
     "let n := r.value * s.cfg.scaleOf r.token",
     "let n := r.value",
     "Accounting/Records.lean", "reclaim_exact"),
    ("earlier-window-accepted", "P4",
     "s.native.seen ≤ s.cfg.mark op.window ∧ WindowOk s.cfg now op.window ∧",
     "True ∧ WindowOk s.cfg now op.window ∧",
     "Accounting/Records.lean", "backed_charge"),
    ("record-kept-at-reclaim", "P5",
     "    regs := erase g s.regs }",
     "    regs := s.regs }",
     "Accounting/Records.lean", "backed_reclaim"),
    ("open-digest-registered-again", "P5",
     "r.digest ∉ s.regs.map (·.1)",
     "True",
     "Accounting/Records.lean", "backed_charge"),
    ("earlier-window-refunded", "P6",
     "if a = r.token ∧ (s.count a).seen = r.chargedIn then ⟨(s.count a).spent - r.value, (s.count a).seen⟩",
     "if a = r.token then ⟨(s.count a).spent - r.value, (s.count a).seen⟩",
     "Accounting/Records.lean", "reclaim_count"),
    ("earlier-window-refunded-native", "P6",
     "if s.native.seen = r.chargedIn then ⟨s.native.spent - min n s.native.spent, s.native.seen⟩",
     "if True then ⟨s.native.spent - min n s.native.spent, s.native.seen⟩",
     "Accounting/Records.lean", "reclaim_native"),
    ("registration-not-in-total", "P7",
     "totalSpent := fun a => if s.cfg.total a = 0 then s.totalSpent a else s.totalSpent a + op.metered a",
     "totalSpent := fun a => if s.cfg.total a = 0 then s.totalSpent a else s.totalSpent a + legsOf a op.legs",
     "Accounting/Records.lean", "backed_charge"),
    ("records-survive-install", "P7",
     "{ installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,\n"
     "    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [], recs := [] }",
     "{ installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,\n"
     "    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := s.regs, recs := [] }",
     "Accounting/Records.lean", "backed_step"),
    ("venue-records-survive-install", "P7",
     "{ installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,\n"
     "    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [], recs := [] }",
     "{ installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,\n"
     "    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [], recs := s.recs }",
     "Accounting/Records.lean", "backed_step"),
    ("return-counted-in-any-period", "P6, a return",
     "if a = r.token ∧ (s.count a).seen = r.period then ⟨(s.count a).spent - r.backPart x, (s.count a).seen⟩",
     "if a = r.token then ⟨(s.count a).spent - r.backPart x, (s.count a).seen⟩",
     "Accounting/Records.lean", "ret_count"),
    ("return-counted-in-any-period-native", "P6, a return",
     "if s.native.seen = r.period then ⟨s.native.spent - min nc s.native.spent, s.native.seen⟩",
     "if True then ⟨s.native.spent - min nc s.native.spent, s.native.seen⟩",
     "Accounting/Records.lean", "ret_native"),
    ("return-not-scaled", "P8, a return",
     "let n := r.back x * s.cfg.scaleOf r.token",
     "let n := r.back x",
     "Accounting/Records.lean", "backed_ret"),
    ("part-kept-at-a-return", "the records",
     "    part := r.part - r.backPart x",
     "    part := r.part",
     "Accounting/Records.lean", "backed_ret"),
    ("sum-kept-at-a-return", "P5, the records",
     "    sum := r.sum - r.back x",
     "    sum := r.sum",
     "Accounting/Records.lean", "backed_ret"),
    ("funding-not-recorded", "P5, the records",
     "    recs := fundRecs m s.recs op.funds }",
     "    recs := s.recs }",
     "Accounting/Records.lean", "backed_charge"),
    ("funded-sum-over-its-width", "widths",
     "  | some r => r.sum + f.amount < 2 ^ 128",
     "  | some r => r.sum + f.amount < 2 ^ 129",
     "Accounting/Funds.lean", "fundsFit_of_ok"),
    ("funded-sum-checked-before-the-operation", "the records",
     "    (c.limit f.token).isSome = true ∧ 0 < f.amount ∧ FundFits recs f ∧ FundsOk c m (fundRec m recs f) t",
     "    (c.limit f.token).isSome = true ∧ 0 < f.amount ∧ FundFits recs f ∧ FundsOk c m recs t",
     "Accounting/Funds.lean", "fundsFit_of_ok"),
    ("funding-of-nothing-accepted", "a witness",
     "    (c.limit f.token).isSome = true ∧ 0 < f.amount ∧ FundFits recs f ∧ FundsOk c m (fundRec m recs f) t",
     "    (c.limit f.token).isSome = true ∧ 0 ≤ f.amount ∧ FundFits recs f ∧ FundsOk c m (fundRec m recs f) t",
     "Accounting/Witness.lean", "example"),
    ("return-without-an-installation", "P3",
     "def RetOk (s : State) (r : Rec) (x : Nat) : Prop := s.installed = true ∧ 0 < r.back x",
     "def RetOk (s : State) (r : Rec) (x : Nat) : Prop := True ∧ 0 < r.back x",
     "Accounting/History.lean", "frozen_without_installation"),
    ("return-of-nothing-accepted", "a witness",
     "def RetOk (s : State) (r : Rec) (x : Nat) : Prop := s.installed = true ∧ 0 < r.back x",
     "def RetOk (s : State) (r : Rec) (x : Nat) : Prop := s.installed = true ∧ True",
     "Accounting/Witness.lean", "example"),
    ("record-of-another-token-funded", "the records",
     "def Funding.key (f : Funding) : Key := (f.name, f.token)",
     "def Funding.key (f : Funding) : Key := (f.name, 0)",
     "Accounting/Funds.lean", "tokens_fundRecs"),
    ("install-not-from-zero", "4.8",
     "installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,",
     "installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 1⟩, totalSpentN := 0,",
     ("Accounting/Carry.lean", "Accounting/Clock.lean", "Accounting/Widths.lean"), "dom_fresh_carry"),
    ("window-after-the-clock", "D3",
     "(now / c.period = w ∧",
     "(now / c.period ≤ w ∧",
     ("Accounting/Clock.lean", "Accounting/Widths.lean"), "mark_of_window"),
    ("marker-without-a-period", "D3, with D6",
     "def Config.mark (c : Config) (w : Nat) : Nat := if c.period = 0 then 0 else w + 1",
     "def Config.mark (c : Config) (w : Nat) : Nat := w + 1",
     ("Accounting/Clock.lean", "Accounting/Widths.lean"), "mark_of_window"),
    ("face-charged-without-scale", "P8",
     "| some f => op.metered f.token * f.scale",
     "| some f => op.metered f.token",
     "Accounting/Records.lean", "metered_scale_le"),
    ("one-second-window", "widths",
     "max c.validAfter (w * c.period) < min c.validUntil ((w + 1) * c.period - 1) ∧",
     "max c.validAfter (w * c.period) ≤ min c.validUntil ((w + 1) * c.period - 1) ∧",
     "Accounting/Widths.lean", "mark_lt"),
    ("record-value-over-its-width", "widths",
     "s.cfg.x402 r.token = true ∧ 0 < r.value ∧ r.value < 2 ^ 128 ∧",
     "s.cfg.x402 r.token = true ∧ 0 < r.value ∧ r.value < 2 ^ 129 ∧",
     "Accounting/Widths.lean", "marksFit_step"),
    ("cap-off-by-one", "widths",
     "op.metered a ≤ l.cap ∧",
     "op.metered a ≤ l.cap + 1 ∧",
     "Accounting/Widths.lean", "charge_fits"),
    ("face-of-any-decimals", "widths",
     "  | some f => f.decimals ≤ 18 ∧ (c.limit f.token).isSome = true",
     "  | some f => (c.limit f.token).isSome = true",
     "Accounting/Widths.lean", "scale_exact"),
    ("reclaim-before-its-time", "witness",
     "s.installed = true ∧ r.validBefore ≤ now ∧ used = false ∧",
     "s.installed = true ∧ True ∧ used = false ∧",
     "Accounting/Witness.lean", "example"),
    ("reclaim-of-a-used-nonce", "witness",
     "s.installed = true ∧ r.validBefore ≤ now ∧ used = false ∧",
     "s.installed = true ∧ r.validBefore ≤ now ∧ True ∧",
     "Accounting/Witness.lean", "example"),
    ("last-window-accepted", "witness",
     "      (w + 1) * c.period < 2 ^ 48)",
     "      True)",
     "Accounting/Witness.lean", "example"),
    ("carried-last-window-accepted", "witness",
     "p.native.seen * c.period < 2 ^ 48 ∧ (p.native.seen - 1) * c.period < c.validUntil)",
     "(p.native.seen - 1) * c.period < 2 ^ 48 ∧ (p.native.seen - 1) * c.period < c.validUntil)",
     "Accounting/Witness.lean", "example"),
]

ERROR = re.compile(r"^error: (Accounting/\w+\.lean):(\d+):\d+:", re.M)
DECL = re.compile(r"^(?:theorem|def|example|instance|structure|inductive)\b\s*([\w.']+)?")


def build(root):
    done = subprocess.run(["lake", "build"], cwd=root, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


def declaration(root, file, line):
    """The declaration that holds a line of a file."""
    lines = (root / file).read_text().splitlines()
    for at in range(min(line, len(lines)) - 1, -1, -1):
        found = DECL.match(lines[at])
        if found:
            return found.group(1) or "example"
    return "?"


def fresh_copy(to):
    shutil.copytree(HERE, to, ignore=shutil.ignore_patterns(".lake"))


def run(mutation, scratch):
    name, prop, old, new, file, decl = mutation
    root = scratch / name
    fresh_copy(root)
    model = root / MODEL
    text = model.read_text()
    if text.count(old) != 1:
        return f"its rule is in {MODEL} {text.count(old)} times, not once"
    model.write_text(text.replace(old, new))
    code, out = build(root)
    if code == 0:
        return "the build passes with the rule broken"
    errors = [(f, int(n)) for f, n in ERROR.findall(out)]
    files = sorted({f for f, _ in errors})
    named = sorted(set(file if isinstance(file, tuple) else (file,)))
    if files != named:
        return f"the build fails in {files or 'no file it names'}, not in {', '.join(named)}"
    hit = sorted({declaration(root, f, n) for f, n in errors})
    if decl not in hit:
        return f"the build fails in {', '.join(hit)}, not in {decl}"
    print(f"  {name} ({prop}): fails in {', '.join(named)}: {', '.join(hit)}", flush=True)
    return None


def main():
    wanted = sys.argv[1:]
    known = [m[0] for m in MUTATIONS]
    for name in wanted:
        if name not in known:
            sys.exit(f"mutations: no mutation named {name}")
    todo = [m for m in MUTATIONS if not wanted or m[0] in wanted]
    with tempfile.TemporaryDirectory() as tmp:
        scratch = pathlib.Path(tmp)
        fresh_copy(scratch / "unchanged")
        code, out = build(scratch / "unchanged")
        if code != 0:
            sys.exit("mutations: the model does not build unchanged:\n" + out)
        failed = []
        for mutation in todo:
            why = run(mutation, scratch)
            if why:
                print(f"  {mutation[0]}: NOT CAUGHT: {why}", flush=True)
                failed.append(mutation[0])
    if failed:
        sys.exit(f"mutations: {len(failed)} of {len(todo)} not caught: {', '.join(failed)}")
    print(f"mutations: {len(todo)} of {len(todo)} caught")


if __name__ == "__main__":
    main()
