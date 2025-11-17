# Decisions Log

## 2025-11-11 — Admin Role Delegation
- Added an `admins` set to `EscrowLedger` so the owner can delegate settler and token management without surrendering full control.
- Introduced `add_admin`, `remove_admin`, and `is_admin` methods along with a shared `assert_owner_or_admin` helper for delegated authority.
- Appended a `migrate` entry point that upgrades existing state by seeding the new admin set with the current owner. This keeps on-chain data compatible after deployment upgrades.
- Updated `README.md` with migration guidance, new command examples, and clarified access-control responsibilities.

## 2025-11-17 — Running Totals Maintenance
- Added `sum_principal` and `sum_winnings` per-token ledgers to maintain totals on every write path (deposits, settlements, withdrawals).
- Introduced helper methods and a `rebuild_totals_from_balances` routine used during migrations to keep aggregates consistent with existing keys.
- Added `migrate_totals` for upgrading from the admin-enabled release without losing historical balance data.
- Updated the README to document the new migration and to note that `get_totals` now returns live values without scanning storage.

