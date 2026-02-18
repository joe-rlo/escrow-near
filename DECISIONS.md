# Decisions Log

## 2025-11-11 — Admin Role Delegation
- Added an `admins` set to `EscrowLedger` so the owner can delegate settler and token management without surrendering full control.
- Introduced `add_admin`, `remove_admin`, and `is_admin` methods along with a shared `assert_owner_or_admin` helper for delegated authority.
- Appended a `migrate` entry point that upgrades existing state by seeding the new admin set with the current owner. This keeps on-chain data compatible after deployment upgrades.
- Updated `README.md` with migration guidance, new command examples, and clarified access-control responsibilities.

## 2025-11-17 — Running Totals Maintenance
- Added `sum_principal` and `sum_winnings` per-token ledgers to maintain totals on every write path (deposits, settlements, withdrawals).
- Introduced owner-only seeding utilities so migrations can accept explicit per-token totals without scanning storage.
- Added the `migrate_totals` initializer plus a `set_token_totals` change method to bridge legacy deployments and reconcile aggregates as needed.
- Updated the README with seed/migration instructions and guidance for keeping `get_totals` accurate going forward.

## 2025-11-18 — Security Review Findings
- Noted that any admin can make themselves a settler via `add_settler`, after which they can fabricate settlements to siphon the house pool into an arbitrary account. Mitigation: restrict settler management to the owner or introduce on-chain signature checks for settlements.
- Identified that `withdraw_winnings`, `withdraw_principal`, and `sweep_fees` call `ft_transfer` without a success callback. If the token transfer fails, user/admin balances stay debited while funds remain in the contract. Mitigation: add a `PromiseOrValue` callback to restore balances on failure or move transfers into a guarded flow that only finalizes after success.
- Applied mitigations by requiring owner-only access for settler management and introducing resolve callbacks that restore balances when downstream FT transfers fail.

## 2026-01-04 — Documentation Sync
- Aligned README with the current contract API: removed obsolete `migrate_totals`/`set_token_totals` guidance, clarified that user totals are hint-only (return zero), updated parameter examples to match defaults, and documented that migration simply seeds the admin set without totals seeding.
