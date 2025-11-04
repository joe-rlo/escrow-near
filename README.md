# Escrow Ledger Contract

A NEAR Protocol smart contract that manages an escrow ledger system for gaming/betting applications. The contract handles user deposits, bet settlements, winnings, and fee collection with a house pool model.

## Overview

The Escrow Ledger Contract is designed to manage funds for gaming or betting platforms on NEAR. It supports:

- **User Principal Balances**: Users deposit tokens that serve as their betting principal
- **Winnings Ledger**: Separate tracking of user winnings that can be withdrawn
- **House Pool**: A shared pool that funds payouts and collects losses
- **Fee Collection**: Automatic fee collection on winnings only
- **Multi-Token Support**: Configurable per-token parameters and settings
- **Settlement System**: Whitelisted settler accounts can settle bets with nonce protection
- **Storage Management**: NEP-145 compliant storage deposit system

## Architecture

### Key Components

1. **Balances**: Per-user, per-token tracking of:
   - `principal`: User's deposited funds available for betting
   - `winnings`: User's accumulated winnings available for withdrawal

2. **House Pool**: Per-token pool that:
   - Receives losses from user bets
   - Funds payouts for winning bets
   - Can be funded via deposits

3. **Fee Vault**: Per-token vault that collects fees from winning settlements

4. **Parameters**: Per-token configuration:
   - `fee_bps_winnings`: Fee percentage on winnings (default: 200 = 2%)
   - `paused`: Whether the token is paused (default: false)
   - `max_payout_bps_of_pool`: Maximum payout as % of pool (default: 5000 = 50%)

5. **Access Control**:
   - **Owner**: Can configure parameters, manage settlers, allow/disallow tokens, sweep fees
   - **Settlers**: Can settle bets (whitelisted accounts)
   - **Users**: Can deposit, withdraw winnings, check balances

### Flow Diagram

```
User Deposit → Principal Balance
                    ↓
           Settle Bet (Loss) → House Pool
           Settle Bet (Win)  → Winnings (after fee) → Fee Vault
                    ↓
           Withdraw Winnings → User Account
```

## Setup

### Prerequisites

1. **Rust**: Install Rust toolchain
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. **cargo-near**: Install the NEAR development toolkit
   ```bash
   cargo install cargo-near
   ```

3. **NEAR CLI** (optional, for deployment): 
   ```bash
   npm install -g near-cli
   ```

### Build

Build the contract:

```bash
cargo near build
```

This will create a `res/escrow_ledger.wasm` file ready for deployment.

### Test

Run unit tests:

```bash
cargo test
```

### Deploy

#### Manual Deployment

Deploy to a testnet account:

```bash
cargo near deploy <account-id>
```

Or using NEAR CLI:

```bash
near deploy --wasmFile res/escrow_ledger.wasm --accountId <account-id>
```

#### Initialize Contract

After deployment, initialize the contract:

```bash
near call <contract-id> new \
  '{"owner": "<owner-account-id>", "allow_tokens": ["<token-account-id>"], "settlers": ["<settler-account-id>"]}' \
  --accountId <owner-account-id>
```

**Parameters:**
- `owner`: Account ID that will have admin privileges
- `allow_tokens`: Array of **full NEAR account IDs** of the token contracts (e.g., `"usdc.near"`, `"wrap.testnet"`). These must be the complete contract addresses of NEP-141 compliant fungible tokens.
- `settlers`: Array of account IDs that can settle bets

**Note**: The `allow_tokens` values must match exactly the account ID of the token contract. When users deposit via `ft_transfer_call`, the token contract calls back to this escrow contract, and the contract verifies the token's account ID against this allowlist.

## How It Works

### 1. Storage Registration

Users must register storage before depositing tokens:

```bash
near call <contract-id> storage_deposit \
  '{"account_id": "<user-account-id>"}' \
  --accountId <user-account-id> \
  --deposit 0.125
```

**Minimum deposit**: 0.125 NEAR (flat fee model)

### 2. Depositing Tokens

#### Deposit as Principal (User Balance)

Users deposit tokens via the FT contract's `ft_transfer_call`:

```bash
near call <token-id> ft_transfer_call \
  '{"receiver_id": "<contract-id>", "amount": "10000000000000000000000000", "msg": "principal", "memo": null}' \
  --accountId <user-account-id> \
  --depositYocto 1 \
  --gas 300000000000000
```

**Note**: The `msg` parameter can be:
- `"principal"` or empty/default: Credits to user's principal balance
- `"pool"`: Adds to house pool

#### Deposit to House Pool

Anyone can deposit tokens to the house pool:

```bash
near call <token-id> ft_transfer_call \
  '{"receiver_id": "<contract-id>", "amount": "50000000000000000000000000", "msg": "pool", "memo": null}' \
  --accountId <account-id> \
  --depositYocto 1 \
  --gas 300000000000000
```

### 3. Settling Bets

Only whitelisted settler accounts can settle bets:

```bash
near call <contract-id> settle_bet \
  '{
    "user": "<user-account-id>",
    "token": "<token-account-id>",
    "gross_win": "0",
    "gross_loss": "5000000000000000000000000",
    "bet_id": "bet_001",
    "nonce": "1",
    "game_id": "game_001"
  }' \
  --accountId <settler-account-id> \
  --depositYocto 1
```

**Parameters:**
- `user`: Account ID of the user
- `token`: Token account ID
- `gross_win`: Winning amount (use "0" for losses)
- `gross_loss`: Loss amount (use "0" for wins)
- `bet_id`: Unique identifier for the bet
- `nonce`: Unique nonce (prevents replay attacks)
- `game_id`: Optional game identifier

**Settlement Logic:**
- **Loss**: Moves funds from user's principal to house pool (no fee)
- **Win**: Moves funds from house pool to user's winnings (after fee deduction)
  - Fee is calculated as: `fee = gross_win * fee_bps_winnings / 10000`
  - Fee goes to fee vault
  - Payout is capped by `max_payout_bps_of_pool`

**Safety Features:**
- Nonce reuse prevention (each nonce can only be used once)
- Cannot have both win and loss positive
- Payout cap protection (relative to pool size)
- Paused token protection

### 4. Withdrawing Winnings

Users can withdraw their winnings:

```bash
near call <contract-id> withdraw_winnings \
  '{"token": "<token-account-id>", "amount": "9800000000000000000000000", "to": null}' \
  --accountId <user-account-id> \
  --depositYocto 1
```

**Parameters:**
- `token`: Token account ID
- `amount`: Amount to withdraw (in token's smallest unit)
- `to`: Optional recipient account (defaults to caller)

**Note**: Users can only withdraw winnings, not principal. Principal is used for betting and moved to pool on losses.

### 5. Admin Functions

#### Set Parameters

```bash
near call <contract-id> set_params \
  '{
    "token": "<token-account-id>",
    "params": {
      "fee_bps_winnings": 300,
      "paused": false,
      "max_payout_bps_of_pool": 6000
    }
  }' \
  --accountId <owner-account-id> \
  --depositYocto 1
```

#### Pause/Unpause Token

```bash
near call <contract-id> set_pause \
  '{"token": "<token-account-id>", "paused": true}' \
  --accountId <owner-account-id> \
  --depositYocto 1
```

#### Manage Settlers

```bash
# Add settler
near call <contract-id> add_settler \
  '{"account": "<settler-account-id>"}' \
  --accountId <owner-account-id> \
  --depositYocto 1

# Remove settler
near call <contract-id> remove_settler \
  '{"account": "<settler-account-id>"}' \
  --accountId <owner-account-id> \
  --depositYocto 1
```

#### Manage Allowed Tokens

```bash
# Allow token
near call <contract-id> allow_token \
  '{"token": "<token-account-id>", "allowed": true}' \
  --accountId <owner-account-id> \
  --depositYocto 1

# Disallow token
near call <contract-id> allow_token \
  '{"token": "<token-account-id>", "allowed": false}' \
  --accountId <owner-account-id> \
  --depositYocto 1
```

**Note**: The `token` parameter must be the **full NEAR account ID** of the token contract (e.g., `"usdc.near"`, `"wrap.testnet"`). This must match exactly the account ID that will appear as `env::predecessor_account_id()` when the token contract calls `ft_on_transfer`.

#### Sweep Fees

```bash
near call <contract-id> sweep_fees \
  '{"token": "<token-account-id>", "to": "<recipient-account-id>", "amount": "200000000000000000000000"}' \
  --accountId <owner-account-id> \
  --depositYocto 1
```

### 6. View Functions

#### Get User Balances

```bash
near view <contract-id> get_user_balances \
  '{"user": "<user-account-id>", "token": "<token-account-id>"}'
```

**Returns:**
```json
{
  "principal": "10000000000000000000000000",
  "winnings": "9800000000000000000000000"
}
```

#### Get Totals

```bash
near view <contract-id> get_totals \
  '{"token": "<token-account-id>"}'
```

**Returns:**
```json
{
  "sum_principal": "0",
  "sum_winnings": "0",
  "house_pool": "50000000000000000000000000",
  "fee_vault": "200000000000000000000000",
  "on_chain_balance_hint": "100000000000000000000000000"
}
```

**Note**: `sum_principal` and `sum_winnings` are currently placeholders (return 0) as full aggregation would require iterating all keys. For production, maintain running totals.

#### Get Parameters

```bash
near view <contract-id> get_params \
  '{"token": "<token-account-id>"}'
```

**Returns:**
```json
{
  "fee_bps_winnings": 200,
  "paused": false,
  "max_payout_bps_of_pool": 5000
}
```

#### Check Storage Registration

```bash
near view <contract-id> storage_balance_of \
  '{"account_id": "<user-account-id>"}'
```

**Returns:** `true` or `false`

## Complete Example Flow

1. **Initialize contract** (owner)
2. **User registers storage** (0.125 NEAR)
3. **User deposits principal** (via FT contract)
4. **Fund house pool** (via FT contract with "pool" message)
5. **Settle bet - loss** (settler): principal → pool
6. **Settle bet - win** (settler): pool → winnings (minus fee)
7. **User withdraws winnings**
8. **Admin sweeps fees**

See `cli_tests_full_flow.sh` for a complete scripted example.

## Testing

### Unit Tests

Run the test suite:

```bash
cargo test
```

Tests cover:
- Contract initialization
- Storage deposit/registration
- Parameter management
- Access control (owner, settler, user)
- Bet settlement logic
- Nonce reuse prevention
- Edge cases

### CLI Testing

The repository includes CLI test scripts:

- `cli_tests.sh`: Basic functionality tests
- `cli_tests_ft_deposit.sh`: FT deposit flow tests
- `cli_tests_full_flow.sh`: Complete end-to-end flow

To use these scripts:

1. Update the account IDs at the top of the script
2. Ensure accounts exist and have sufficient balance
3. Deploy the contract
4. Run the script:

```bash
chmod +x cli_tests_full_flow.sh
./cli_tests_full_flow.sh
```

## Security Considerations

1. **Nonce System**: Each settlement must use a unique nonce to prevent replay attacks
2. **Access Control**: Only whitelisted settlers can settle bets
3. **Payout Caps**: Maximum payout is capped relative to pool size to prevent drain
4. **Pause Mechanism**: Owner can pause tokens to stop new settlements
5. **Fee Collection**: Fees are collected only on winnings, not losses
6. **Storage Management**: Users must register storage before depositing

## Default Parameters

- **Fee on Winnings**: 2% (200 basis points)
- **Max Payout**: 50% of pool (5000 basis points)
- **Storage Deposit**: 0.125 NEAR (flat fee)

## Contract Interface

### Change Functions (require attached deposit)

- `new(owner, allow_tokens, settlers)` - Initialize contract
- `storage_deposit(account_id)` - Register storage (0.125 NEAR)
- `ft_on_transfer(sender_id, amount, msg)` - Handle FT deposits
- `settle_bet(user, token, gross_win, gross_loss, bet_id, nonce, game_id)` - Settle bet (1 yocto)
- `withdraw_winnings(token, amount, to)` - Withdraw winnings (1 yocto)
- `set_params(token, params)` - Set parameters (owner, 1 yocto)
- `set_pause(token, paused)` - Pause/unpause (owner, 1 yocto)
- `add_settler(account)` - Add settler (owner, 1 yocto)
- `remove_settler(account)` - Remove settler (owner, 1 yocto)
- `allow_token(token, allowed)` - Allow/disallow token (owner, 1 yocto)
- `sweep_fees(token, to, amount)` - Sweep fees (owner, 1 yocto)

### View Functions (no deposit)

- `get_user_balances(user, token)` - Get user balances
- `get_totals(token)` - Get aggregate totals
- `get_params(token)` - Get token parameters
- `storage_balance_of(account_id)` - Check storage registration

## Gas Costs

- **FT Transfer**: ~10 Tgas (used for transfers)
- **Settlement**: ~50-100 Tgas (depends on storage operations)
- **Storage Deposit**: ~5 Tgas
- **Withdraw**: ~10 Tgas (FT transfer)

## Useful Links

- [cargo-near](https://github.com/near/cargo-near) - NEAR smart contract development toolkit for Rust
- [near CLI](https://near.cli.rs) - Interact with NEAR blockchain from command line
- [NEAR Rust SDK Documentation](https://docs.near.org/sdk/rust/introduction)
- [NEAR Documentation](https://docs.near.org)
- [NEP-141](https://nomicon.io/Standards/Tokens/FungibleToken/Core) - Fungible Token Standard
- [NEP-145](https://nomicon.io/Standards/StorageManagement) - Storage Management Standard

## License

This project is open source. Check the repository for license details.
