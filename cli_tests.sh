#!/bin/bash

# CLI Test Script for Escrow Ledger Contract
# This script demonstrates how to interact with the contract using NEAR CLI
# 
# Prerequisites:
# - near-cli installed: npm install -g near-cli
# - Contract deployed to a testnet account
# - Test accounts created (owner, settler, user, token)
# - Sufficient NEAR balance on test accounts

set -e  # Exit on error

# Configuration - Update these with your test account IDs
CONTRACT_ID="escrow.testnet"
OWNER_ID="owner.testnet"
SETTLER_ID="settler.testnet"
USER_ID="user.testnet"
TOKEN_ID="token.testnet"

# Colors for output
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo -e "${BLUE}=== Escrow Ledger Contract CLI Tests ===${NC}\n"

# Function to print section headers
print_section() {
    echo -e "\n${GREEN}--- $1 ---${NC}\n"
}

# Function to execute and display command
run_command() {
    echo -e "${YELLOW}Running:${NC} $1"
    eval "$1"
    echo ""
}

# 1. Initialize Contract
print_section "1. Initialize Contract"
run_command "near call $CONTRACT_ID new \
    '{\"owner\": \"$OWNER_ID\", \"allow_tokens\": [\"$TOKEN_ID\"], \"settlers\": [\"$SETTLER_ID\"]}' \
    --accountId $OWNER_ID"

# 2. Storage Deposit
print_section "2. User Storage Deposit"
run_command "near call $CONTRACT_ID storage_deposit \
    '{\"account_id\": \"$USER_ID\"}' \
    --accountId $USER_ID \
    --deposit 0.125"

# 3. Check Storage Balance
print_section "3. Check Storage Balance"
run_command "near view $CONTRACT_ID storage_balance_of \
    '{\"account_id\": \"$USER_ID\"}'"

# 4. Get Initial User Balances
print_section "4. Get Initial User Balances"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

# 5. Get Initial Totals
print_section "5. Get Initial Totals"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

# 6. Get Default Params
print_section "6. Get Default Params"
run_command "near view $CONTRACT_ID get_params \
    '{\"token\": \"$TOKEN_ID\"}'"

# 7. Admin: Set Params
print_section "7. Admin: Set Params"
run_command "near call $CONTRACT_ID set_params \
    '{\"token\": \"$TOKEN_ID\", \"params\": {\"fee_bps_winnings\": 300, \"paused\": false, \"max_payout_bps_of_pool\": 6000}}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

# 8. Admin: Pause Token
print_section "8. Admin: Pause Token"
run_command "near call $CONTRACT_ID set_pause \
    '{\"token\": \"$TOKEN_ID\", \"paused\": true}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

# 9. Admin: Unpause Token
print_section "9. Admin: Unpause Token"
run_command "near call $CONTRACT_ID set_pause \
    '{\"token\": \"$TOKEN_ID\", \"paused\": false}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

# 10. Admin: Add Settler
print_section "10. Admin: Add Settler"
NEW_SETTLER="newsettler.testnet"
run_command "near call $CONTRACT_ID add_settler \
    '{\"account\": \"$NEW_SETTLER\"}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

# 11. Admin: Remove Settler
print_section "11. Admin: Remove Settler"
run_command "near call $CONTRACT_ID remove_settler \
    '{\"account\": \"$NEW_SETTLER\"}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

# 12. Admin: Allow Token
print_section "12. Admin: Allow/Disallow Token"
run_command "near call $CONTRACT_ID allow_token \
    '{\"token\": \"$TOKEN_ID\", \"allowed\": false}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

run_command "near call $CONTRACT_ID allow_token \
    '{\"token\": \"$TOKEN_ID\", \"allowed\": true}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

# 13. Settler: Settle Bet (No-op)
print_section "13. Settler: Settle Bet (No-op)"
run_command "near call $CONTRACT_ID settle_bet \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\", \"gross_win\": \"0\", \"gross_loss\": \"0\", \"bet_id\": \"bet_001\", \"nonce\": \"1\", \"game_id\": null}' \
    --accountId $SETTLER_ID \
    --depositYocto 1"

# 14. Settler: Settle Bet with Loss (will fail without principal balance)
print_section "14. Settler: Settle Bet with Loss (will fail without principal)"
run_command "near call $CONTRACT_ID settle_bet \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\", \"gross_win\": \"0\", \"gross_loss\": \"1000000000000000000000000\", \"bet_id\": \"bet_002\", \"nonce\": \"2\", \"game_id\": null}' \
    --accountId $SETTLER_ID \
    --depositYocto 1 || echo 'Expected failure: insufficient principal'"

# 15. Settler: Settle Bet with Win (will fail without pool balance)
print_section "15. Settler: Settle Bet with Win (will fail without pool)"
run_command "near call $CONTRACT_ID settle_bet \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\", \"gross_win\": \"1000000000000000000000000\", \"gross_loss\": \"0\", \"bet_id\": \"bet_003\", \"nonce\": \"3\", \"game_id\": null}' \
    --accountId $SETTLER_ID \
    --depositYocto 1 || echo 'Expected failure: pool underflow'"

# 16. Test Nonce Reuse Prevention
print_section "16. Test Nonce Reuse Prevention"
run_command "near call $CONTRACT_ID settle_bet \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\", \"gross_win\": \"0\", \"gross_loss\": \"0\", \"bet_id\": \"bet_004\", \"nonce\": \"1\", \"game_id\": null}' \
    --accountId $SETTLER_ID \
    --depositYocto 1 || echo 'Expected failure: nonce already used'"

# 17. Get Updated Totals
print_section "17. Get Updated Totals After Settlements"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

# 18. Get Updated User Balances
print_section "18. Get Updated User Balances"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

# 19. User: Withdraw Winnings (will fail without winnings)
print_section "19. User: Withdraw Winnings (will fail without winnings)"
run_command "near call $CONTRACT_ID withdraw_winnings \
    '{\"token\": \"$TOKEN_ID\", \"amount\": \"1000000000000000000000000\", \"to\": null}' \
    --accountId $USER_ID \
    --depositYocto 1 || echo 'Expected failure: insufficient winnings'"

# 20. Admin: Sweep Fees (will fail without fees)
print_section "20. Admin: Sweep Fees (will fail without fees)"
run_command "near call $CONTRACT_ID sweep_fees \
    '{\"token\": \"$TOKEN_ID\", \"to\": \"$OWNER_ID\", \"amount\": \"1000000000000000000000000\"}' \
    --accountId $OWNER_ID \
    --depositYocto 1 || echo 'Expected failure: insufficient fee vault'"

echo -e "\n${GREEN}=== CLI Tests Complete ===${NC}"
echo -e "${YELLOW}Note: Some operations may fail as expected due to missing prerequisites${NC}"
echo -e "${YELLOW}(e.g., FT deposits, pool balances, etc.)${NC}\n"


