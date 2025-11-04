#!/bin/bash

# CLI Test Script: Full Escrow Flow
# This demonstrates a complete flow: deposit -> settle -> withdraw
# 
# Prerequisites:
# - Contract deployed and initialized
# - FT contract deployed
# - All test accounts created with sufficient balance

set -e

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
RED='\033[0;31m'
NC='\033[0m' # No Color

echo -e "${BLUE}=== Full Escrow Flow Test ===${NC}\n"

# Function to print section headers
print_section() {
    echo -e "\n${GREEN}--- $1 ---${NC}\n"
}

# Function to print error
print_error() {
    echo -e "${RED}Error: $1${NC}\n"
}

# Function to execute and display command
run_command() {
    echo -e "${YELLOW}Running:${NC} $1"
    if eval "$1"; then
        echo -e "${GREEN}✓ Success${NC}\n"
    else
        print_error "Command failed"
        return 1
    fi
}

# Step 1: Setup
print_section "Step 1: Setup"
echo "1.1: Initialize contract (if not already done)"
echo "near call $CONTRACT_ID new \\"
echo "    '{\"owner\": \"$OWNER_ID\", \"allow_tokens\": [\"$TOKEN_ID\"], \"settlers\": [\"$SETTLER_ID\"]}' \\"
echo "    --accountId $OWNER_ID"
echo ""

echo "1.2: User storage deposit"
run_command "near call $CONTRACT_ID storage_deposit \
    '{\"account_id\": \"$USER_ID\"}' \
    --accountId $USER_ID \
    --deposit 0.125"

# Step 2: Deposit Principal
print_section "Step 2: User Deposits Principal"
echo "2.1: User deposits tokens as principal via FT contract"
echo "This requires calling the FT contract's ft_transfer_call:"
echo ""
echo "near call $TOKEN_ID ft_transfer_call \\"
echo "    '{\"receiver_id\": \"$CONTRACT_ID\", \"amount\": \"10000000000000000000000000\", \"msg\": \"principal\", \"memo\": null}' \\"
echo "    --accountId $USER_ID \\"
echo "    --depositYocto 1 \\"
echo "    --gas 300000000000000"
echo ""
echo "After running the above command, check balances:"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

# Step 3: Deposit to Pool
print_section "Step 3: Deposit to House Pool"
echo "3.1: Deposit tokens to house pool (can be done by anyone)"
echo "near call $TOKEN_ID ft_transfer_call \\"
echo "    '{\"receiver_id\": \"$CONTRACT_ID\", \"amount\": \"50000000000000000000000000\", \"msg\": \"pool\", \"memo\": null}' \\"
echo "    --accountId $OWNER_ID \\"
echo "    --depositYocto 1 \\"
echo "    --gas 300000000000000"
echo ""
echo "After running the above command, check totals:"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

# Step 4: Settle Bet - Loss
print_section "Step 4: Settle Bet - User Loses"
run_command "near call $CONTRACT_ID settle_bet \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\", \"gross_win\": \"0\", \"gross_loss\": \"5000000000000000000000000\", \"bet_id\": \"bet_full_flow_001\", \"nonce\": \"1001\", \"game_id\": \"game_001\"}' \
    --accountId $SETTLER_ID \
    --depositYocto 1"

echo "Check balances after loss:"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

echo "Check totals after loss:"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

# Step 5: Settle Bet - Win
print_section "Step 5: Settle Bet - User Wins"
run_command "near call $CONTRACT_ID settle_bet \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\", \"gross_win\": \"10000000000000000000000000\", \"gross_loss\": \"0\", \"bet_id\": \"bet_full_flow_002\", \"nonce\": \"1002\", \"game_id\": \"game_002\"}' \
    --accountId $SETTLER_ID \
    --depositYocto 1"

echo "Check balances after win:"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

echo "Check totals after win:"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

# Step 6: Withdraw Winnings
print_section "Step 6: User Withdraws Winnings"
run_command "near call $CONTRACT_ID withdraw_winnings \
    '{\"token\": \"$TOKEN_ID\", \"amount\": \"9800000000000000000000000\", \"to\": null}' \
    --accountId $USER_ID \
    --depositYocto 1"

echo "Check balances after withdrawal:"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

# Step 7: Admin Sweep Fees
print_section "Step 7: Admin Sweeps Fees"
run_command "near call $CONTRACT_ID sweep_fees \
    '{\"token\": \"$TOKEN_ID\", \"to\": \"$OWNER_ID\", \"amount\": \"200000000000000000000000\"}' \
    --accountId $OWNER_ID \
    --depositYocto 1"

echo "Check totals after fee sweep:"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

echo -e "\n${GREEN}=== Full Flow Test Complete ===${NC}\n"
echo -e "${YELLOW}Summary of flow:${NC}"
echo "  1. User deposits storage"
echo "  2. User deposits principal via FT"
echo "  3. Pool deposits via FT"
echo "  4. Settle bet (loss) - moves principal to pool"
echo "  5. Settle bet (win) - moves pool to winnings (minus fee)"
echo "  6. User withdraws winnings"
echo "  7. Admin sweeps accumulated fees"


