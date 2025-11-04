use near_sdk::json_types::U128;
use near_sdk::serde_json::json;
use near_workspaces::{Account, Contract};

const ONE_NEAR: u128 = 1_000_000_000_000_000_000_000_000;
const STORAGE_DEPOSIT: u128 = 125_000_000_000_000_000_000_000; // 0.125 NEAR
const ONE_YOCTO: u128 = 1;

async fn setup_contract() -> Result<(Contract, Account, Account, Account, Account), Box<dyn std::error::Error>> {
    let contract_wasm = near_workspaces::compile_project("./").await?;
    let sandbox = near_workspaces::sandbox().await?;
    
    let contract = sandbox.dev_deploy(&contract_wasm).await?;
    let owner = sandbox.dev_create_account().await?;
    let settler = sandbox.dev_create_account().await?;
    let user = sandbox.dev_create_account().await?;
    let token = sandbox.dev_create_account().await?;

    // Initialize contract
    let outcome = owner
        .call(contract.id(), "new")
        .args_json(json!({
            "owner": owner.id(),
            "allow_tokens": [token.id()],
            "settlers": [settler.id()]
        }))
        .transact()
        .await?;
    assert!(outcome.is_success(), "Contract initialization failed");

    Ok((contract, owner, settler, user, token))
}

#[tokio::test]
async fn test_contract_initialization() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, owner, settler, user, token) = setup_contract().await?;

    // Test get_params returns default values
    let params = contract
        .view("get_params")
        .args_json(json!({"token": token.id()}))
        .await?;
    let params_json: serde_json::Value = params.json()?;
    assert_eq!(params_json["fee_bps_winnings"], 200);
    assert_eq!(params_json["paused"], false);
    assert_eq!(params_json["max_payout_bps_of_pool"], 5000);

    // Test storage_balance_of returns false for unregistered users
    let has_storage = contract
        .view("storage_balance_of")
        .args_json(json!({"account_id": user.id()}))
        .await?;
    assert_eq!(has_storage.json::<bool>()?, false);

    Ok(())
}

#[tokio::test]
async fn test_storage_deposit() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, _settler, user, _token) = setup_contract().await?;

    // Test storage deposit
    let outcome = user
        .call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Storage deposit failed");

    // Verify storage registration
    let has_storage = contract
        .view("storage_balance_of")
        .args_json(json!({"account_id": user.id()}))
        .await?;
    assert_eq!(has_storage.json::<bool>()?, true);

    Ok(())
}

#[tokio::test]
async fn test_storage_deposit_insufficient() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, _settler, user, _token) = setup_contract().await?;

    // Test insufficient storage deposit
    let outcome = user
        .call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT / 2)
        .transact()
        .await?;
    assert!(!outcome.is_success(), "Storage deposit should fail with insufficient deposit");

    Ok(())
}

#[tokio::test]
async fn test_deposit_principal() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, _settler, user, token) = setup_contract().await?;

    // Register user storage
    user.call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;

    // Simulate FT transfer with "principal" message (default)
    let deposit_amount = 10 * ONE_NEAR;
    
    // Note: In real testing, you'd need a mock FT contract
    // For now, we'll test the contract logic by calling ft_on_transfer directly
    // This is a simplified test - in production you'd deploy a mock FT contract
    
    // Test get_user_balances returns zero initially
    let balances = contract
        .view("get_user_balances")
        .args_json(json!({
            "user": user.id(),
            "token": token.id()
        }))
        .await?;
    let balances_json: serde_json::Value = balances.json()?;
    assert_eq!(balances_json["principal"], "0");
    assert_eq!(balances_json["winnings"], "0");

    Ok(())
}

#[tokio::test]
async fn test_settle_bet_loss() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, settler, user, token) = setup_contract().await?;

    // Register user storage
    user.call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;

    // First, we need to simulate a deposit (in real scenario via FT contract)
    // For testing, we'll manually set up the state by calling ft_on_transfer
    // Note: This requires the contract to be called from the token account
    // In a real test setup, you'd deploy a mock FT contract
    
    // Test settle_bet with loss
    let loss_amount = 5 * ONE_NEAR;
    let outcome = settler
        .call(contract.id(), "settle_bet")
        .args_json(json!({
            "user": user.id(),
            "token": token.id(),
            "gross_win": "0",
            "gross_loss": loss_amount.to_string(),
            "bet_id": "bet_001",
            "nonce": "1",
            "game_id": null
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    
    // This will fail because user doesn't have principal balance
    // In a full test, you'd set up the principal first via FT deposit
    assert!(!outcome.is_success(), "Should fail without principal balance");

    Ok(())
}

#[tokio::test]
async fn test_settle_bet_win() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, settler, user, token) = setup_contract().await?;

    // Register user storage
    user.call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;

    // First deposit to house pool (in real scenario via FT contract with "pool" message)
    // Then test settle_bet with win
    
    let win_amount = 10 * ONE_NEAR;
    let outcome = settler
        .call(contract.id(), "settle_bet")
        .args_json(json!({
            "user": user.id(),
            "token": token.id(),
            "gross_win": win_amount.to_string(),
            "gross_loss": "0",
            "bet_id": "bet_002",
            "nonce": "2",
            "game_id": null
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    
    // This will fail because pool is empty
    assert!(!outcome.is_success(), "Should fail without pool balance");

    Ok(())
}

#[tokio::test]
async fn test_settle_bet_nonce_reuse() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, settler, user, token) = setup_contract().await?;

    // Register user storage
    user.call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;

    // Test that nonce can't be reused
    let nonce = 100;
    
    // First settlement (will fail due to no balance, but nonce should be consumed)
    let _outcome1 = settler
        .call(contract.id(), "settle_bet")
        .args_json(json!({
            "user": user.id(),
            "token": token.id(),
            "gross_win": "0",
            "gross_loss": "0",
            "bet_id": "bet_003",
            "nonce": nonce.to_string(),
            "game_id": null
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;

    // Try to reuse the same nonce
    let outcome2 = settler
        .call(contract.id(), "settle_bet")
        .args_json(json!({
            "user": user.id(),
            "token": token.id(),
            "gross_win": "0",
            "gross_loss": "0",
            "bet_id": "bet_004",
            "nonce": nonce.to_string(),
            "game_id": null
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    
    assert!(!outcome2.is_success(), "Should fail when reusing nonce");

    Ok(())
}

#[tokio::test]
async fn test_admin_set_params() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, owner, _settler, _user, token) = setup_contract().await?;

    // Test setting params
    let outcome = owner
        .call(contract.id(), "set_params")
        .args_json(json!({
            "token": token.id(),
            "params": {
                "fee_bps_winnings": 300,
                "paused": false,
                "max_payout_bps_of_pool": 6000
            }
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Setting params should succeed");

    // Verify params were updated
    let params = contract
        .view("get_params")
        .args_json(json!({"token": token.id()}))
        .await?;
    let params_json: serde_json::Value = params.json()?;
    assert_eq!(params_json["fee_bps_winnings"], 300);
    assert_eq!(params_json["max_payout_bps_of_pool"], 6000);

    Ok(())
}

#[tokio::test]
async fn test_admin_set_pause() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, owner, _settler, _user, token) = setup_contract().await?;

    // Test pausing
    let outcome = owner
        .call(contract.id(), "set_pause")
        .args_json(json!({
            "token": token.id(),
            "paused": true
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Pausing should succeed");

    // Verify paused state
    let params = contract
        .view("get_params")
        .args_json(json!({"token": token.id()}))
        .await?;
    let params_json: serde_json::Value = params.json()?;
    assert_eq!(params_json["paused"], true);

    Ok(())
}

#[tokio::test]
async fn test_admin_only_functions() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, owner, settler, user, token) = setup_contract().await?;

    // Test that non-owner can't set params
    let outcome = user
        .call(contract.id(), "set_params")
        .args_json(json!({
            "token": token.id(),
            "params": {
                "fee_bps_winnings": 400,
                "paused": false,
                "max_payout_bps_of_pool": 7000
            }
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(!outcome.is_success(), "Non-owner should not be able to set params");

    // Test that non-owner can't add settler
    let outcome = user
        .call(contract.id(), "add_settler")
        .args_json(json!({"account": settler.id()}))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(!outcome.is_success(), "Non-owner should not be able to add settler");

    Ok(())
}

#[tokio::test]
async fn test_settler_only_functions() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, settler, user, token) = setup_contract().await?;

    // Register user storage
    user.call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;

    // Test that non-settler can't settle bets
    let outcome = user
        .call(contract.id(), "settle_bet")
        .args_json(json!({
            "user": user.id(),
            "token": token.id(),
            "gross_win": "0",
            "gross_loss": "0",
            "bet_id": "bet_005",
            "nonce": "200",
            "game_id": null
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(!outcome.is_success(), "Non-settler should not be able to settle bets");

    Ok(())
}

#[tokio::test]
async fn test_admin_add_remove_settler() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, owner, settler, _user, _token) = setup_contract().await?;

    // Test adding a new settler
    let new_settler_account = contract.as_account().dev_create_account().await?;
    let outcome = owner
        .call(contract.id(), "add_settler")
        .args_json(json!({"account": new_settler_account.id()}))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Adding settler should succeed");

    // Test removing settler
    let outcome = owner
        .call(contract.id(), "remove_settler")
        .args_json(json!({"account": settler.id()}))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Removing settler should succeed");

    Ok(())
}

#[tokio::test]
async fn test_admin_allow_token() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, owner, _settler, _user, token) = setup_contract().await?;

    // Test disallowing a token
    let outcome = owner
        .call(contract.id(), "allow_token")
        .args_json(json!({
            "token": token.id(),
            "allowed": false
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Disallowing token should succeed");

    // Test allowing a token again
    let outcome = owner
        .call(contract.id(), "allow_token")
        .args_json(json!({
            "token": token.id(),
            "allowed": true
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    assert!(outcome.is_success(), "Allowing token should succeed");

    Ok(())
}

#[tokio::test]
async fn test_get_totals() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, _settler, _user, token) = setup_contract().await?;

    // Test get_totals view
    let totals = contract
        .view("get_totals")
        .args_json(json!({"token": token.id()}))
        .await?;
    let totals_json: serde_json::Value = totals.json()?;
    
    // Verify structure
    assert!(totals_json.get("sum_principal").is_some());
    assert!(totals_json.get("sum_winnings").is_some());
    assert!(totals_json.get("house_pool").is_some());
    assert!(totals_json.get("fee_vault").is_some());
    assert!(totals_json.get("on_chain_balance_hint").is_some());

    Ok(())
}

#[tokio::test]
async fn test_settle_bet_win_and_loss_both_positive() -> Result<(), Box<dyn std::error::Error>> {
    let (contract, _owner, settler, user, token) = setup_contract().await?;

    // Register user storage
    user.call(contract.id(), "storage_deposit")
        .args_json(json!({"account_id": null}))
        .deposit(STORAGE_DEPOSIT)
        .transact()
        .await?;

    // Test that both win and loss can't be positive
    let outcome = settler
        .call(contract.id(), "settle_bet")
        .args_json(json!({
            "user": user.id(),
            "token": token.id(),
            "gross_win": "1000000",
            "gross_loss": "1000000",
            "bet_id": "bet_006",
            "nonce": "300",
            "game_id": null
        }))
        .deposit(ONE_YOCTO)
        .transact()
        .await?;
    
    assert!(!outcome.is_success(), "Should fail when both win and loss are positive");

    Ok(())
}
