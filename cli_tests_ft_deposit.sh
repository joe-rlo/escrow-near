#!/bin/bash

# CLI Test Script for FT Deposit Flow
# This demonstrates how to interact with the contract via FT transfers
# 
# Prerequisites:
# - A mock FT contract deployed (or use existing FT like USDC on testnet)
# - Contract deployed and initialized
# - Test accounts created with sufficient balance

set -e

# Configuration - Update these with your test account IDs
CONTRACT_ID="escrow.testnet"
USER_ID="user.testnet"
TOKEN_ID="token.testnet"  # Your FT contract account ID

# Colors for output
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo -e "${BLUE}=== FT Deposit Flow Tests ===${NC}\n"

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

# 1. User deposits storage first
print_section "1. User Storage Deposit"
run_command "near call $CONTRACT_ID storage_deposit \
    '{\"account_id\": \"$USER_ID\"}' \
    --accountId $USER_ID \
    --deposit 0.125"

# 2. FT Deposit as Principal (default message)
print_section "2. FT Transfer as Principal Deposit"
echo "Note: This requires calling ft_transfer on the FT contract with the escrow contract as receiver"
echo "The FT contract will then call ft_on_transfer on the escrow contract"
echo ""
echo "Example FT transfer command:"
echo "near call $TOKEN_ID ft_transfer \\"
echo "    '{\"receiver_id\": \"$CONTRACT_ID\", \"amount\": \"1000000000000000000000000\", \"memo\": null}' \\"
echo "    --accountId $USER_ID \\"
echo "    --depositYocto 1"
echo ""
echo "Or with explicit message for principal:"
echo "near call $TOKEN_ID ft_transfer_call \\"
echo "    '{\"receiver_id\": \"$CONTRACT_ID\", \"amount\": \"1000000000000000000000000\", \"msg\": \"principal\", \"memo\": null}' \\"
echo "    --accountId $USER_ID \\"
echo "    --depositYocto 1 \\"
echo "    --gas 300000000000000"

# 3. FT Deposit to Pool
print_section "3. FT Transfer to House Pool"
echo "Example FT transfer to pool:"
echo "near call $TOKEN_ID ft_transfer_call \\"
echo "    '{\"receiver_id\": \"$CONTRACT_ID\", \"amount\": \"5000000000000000000000000\", \"msg\": \"pool\", \"memo\": null}' \\"
echo "    --accountId $USER_ID \\"
echo "    --depositYocto 1 \\"
echo "    --gas 300000000000000"

# 4. Check balances after deposit
print_section "4. Check User Balances After Deposit"
run_command "near view $CONTRACT_ID get_user_balances \
    '{\"user\": \"$USER_ID\", \"token\": \"$TOKEN_ID\"}'"

# 5. Check totals after deposit
print_section "5. Check Totals After Deposit"
run_command "near view $CONTRACT_ID get_totals \
    '{\"token\": \"$TOKEN_ID\"}'"

echo -e "\n${GREEN}=== FT Deposit Flow Complete ===${NC}"
echo -e "${YELLOW}Note: Actual FT transfers require a deployed FT contract${NC}\n"


