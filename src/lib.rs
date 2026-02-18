// src/lib.rs
use borsh::{BorshDeserialize, BorshSerialize};
use near_sdk::collections::{LookupMap, LookupSet, UnorderedSet};
use near_sdk::json_types::U128;
use near_sdk::{
    env, near_bindgen, require, AccountId, BorshStorageKey, PanicOnDefault, Promise, PromiseOrValue,
    Gas, PromiseResult, NearToken,
};
use near_sdk::serde::{Deserialize, Serialize};
use schemars::JsonSchema;

const GAS_FOR_FT_TRANSFER: Gas = Gas::from_tgas(10); // 10 Tgas
const GAS_FOR_RESOLVE_TRANSFER: Gas = Gas::from_tgas(5); // 5 Tgas
const ONE_YOCTO: NearToken = NearToken::from_yoctonear(1);
const BASIS_POINTS: u128 = 10_000;

#[derive(BorshSerialize, BorshStorageKey)]
enum StorageKey {
    Balances,
    HousePool,
    FeeVault,
    Params,
    Settlers,
    UsedNonces,
    AllowTokens,
    StorageRegistry,
    Admins,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, BorshDeserialize, BorshSerialize)]
#[serde(crate = "near_sdk::serde")]
pub struct Balances {
    pub principal: u128,
    pub winnings: u128,
}

#[derive(Clone, Serialize, Deserialize, BorshDeserialize, BorshSerialize, JsonSchema)]
#[serde(crate = "near_sdk::serde")]
pub struct Params {
    pub fee_bps_winnings: u16, // fee on winnings only
    pub paused: bool,
    pub max_payout_bps_of_pool: u16, // cap each settlement payout vs pool
}

impl Default for Params {
    fn default() -> Self {
        Self {
            fee_bps_winnings: 500, // 2%
            paused: false,
            max_payout_bps_of_pool: 5_000, // 50% of pool
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(crate = "near_sdk::serde")]
pub struct BalancesView {
    #[schemars(with = "String")]
    pub principal: U128,
    #[schemars(with = "String")]
    pub winnings: U128,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(crate = "near_sdk::serde")]
pub struct TotalsView {
    #[schemars(with = "String")]
    pub sum_principal: U128,
    #[schemars(with = "String")]
    pub sum_winnings: U128,
    #[schemars(with = "String")]
    pub house_pool: U128,
    #[schemars(with = "String")]
    pub fee_vault: U128,
    #[schemars(with = "String")]
    pub on_chain_balance_hint: U128,
}

#[near_bindgen]
#[derive(BorshDeserialize, BorshSerialize, PanicOnDefault)]
pub struct EscrowLedger {
    owner: AccountId,

    // Composite key: token|0x1f|user
    balances: LookupMap<Vec<u8>, Balances>,

    // Per token ledgers
    house_pool: LookupMap<AccountId, u128>,
    fee_vault: LookupMap<AccountId, u128>,
    params: LookupMap<AccountId, Params>,

    settlers: UnorderedSet<AccountId>,
    used_nonces: LookupSet<u128>,
    allow_tokens: UnorderedSet<AccountId>,

    // Minimal storage registry: who pre-paid for storage
    storage_registry: LookupSet<AccountId>,

    admins: UnorderedSet<AccountId>,
}

#[derive(BorshDeserialize, BorshSerialize)]
struct LegacyEscrowLedger {
    owner: AccountId,
    balances: LookupMap<Vec<u8>, Balances>,
    house_pool: LookupMap<AccountId, u128>,
    fee_vault: LookupMap<AccountId, u128>,
    params: LookupMap<AccountId, Params>,
    settlers: UnorderedSet<AccountId>,
    used_nonces: LookupSet<u128>,
    allow_tokens: UnorderedSet<AccountId>,
    storage_registry: LookupSet<AccountId>,
}

#[near_bindgen]
impl EscrowLedger {
    #[init]
    pub fn new(owner: AccountId, allow_tokens: Vec<AccountId>, settlers: Vec<AccountId>) -> Self {
        let mut s = Self {
            owner,
            balances: LookupMap::new(StorageKey::Balances),
            house_pool: LookupMap::new(StorageKey::HousePool),
            fee_vault: LookupMap::new(StorageKey::FeeVault),
            params: LookupMap::new(StorageKey::Params),
            settlers: UnorderedSet::new(StorageKey::Settlers),
            used_nonces: LookupSet::new(StorageKey::UsedNonces),
            allow_tokens: UnorderedSet::new(StorageKey::AllowTokens),
            storage_registry: LookupSet::new(StorageKey::StorageRegistry),
            admins: UnorderedSet::new(StorageKey::Admins),
        };
        for t in allow_tokens {
            s.allow_tokens.insert(&t);
        }
        for a in settlers {
            s.settlers.insert(&a);
        }
        s.admins.insert(&s.owner);
        s
    }

    /* ============ NEP-145 minimal storage management ============ */
    #[payable]
    pub fn storage_deposit(&mut self, account_id: Option<AccountId>) {
        let deposit = env::attached_deposit();
        // Flat fee model. Adjust as you like.
        let min_required = NearToken::from_yoctonear(125_000_000_000_000_000_000_000); // 0.125 NEAR
        require!(deposit >= min_required, "insufficient deposit");
        let acc = account_id.unwrap_or_else(env::predecessor_account_id);
        self.storage_registry.insert(&acc);
        let refund = deposit.saturating_sub(min_required);
        if refund > NearToken::from_yoctonear(0) {
            Promise::new(env::predecessor_account_id()).transfer(refund);
        }
    }

    pub fn storage_balance_of(&self, account_id: AccountId) -> bool {
        self.storage_registry.contains(&account_id)
    }

    /* ===================== User views ===================== */
    pub fn get_user_balances(&self, user: AccountId, token: AccountId) -> BalancesView {
        let b = self.balances.get(&key(&token, &user)).unwrap_or_default();
        BalancesView {
            principal: U128(b.principal),
            winnings: U128(b.winnings),
        }
    }

    pub fn get_totals(&self, token: AccountId) -> TotalsView {
        let (sum_principal, sum_winnings) = self.sum_user_balances(&token);
        let pool = self.house_pool.get(&token).unwrap_or(0);
        let vault = self.fee_vault.get(&token).unwrap_or(0);
        TotalsView {
            sum_principal: U128(sum_principal),
            sum_winnings: U128(sum_winnings),
            house_pool: U128(pool),
            fee_vault: U128(vault),
            on_chain_balance_hint: U128(env::account_balance().as_yoctonear()),
        }
    }

    pub fn get_params(&self, token: AccountId) -> Params {
        self.params.get(&token).unwrap_or_default()
    }

    pub fn is_admin(&self, account_id: AccountId) -> bool {
        if account_id == self.owner {
            return true;
        }
        self.admins.contains(&account_id)
    }

    /* ===================== Admin ===================== */
    #[payable]
    pub fn set_params(&mut self, token: AccountId, params: Params) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        self.params.insert(&token, &params);
    }

    #[payable]
    pub fn set_pause(&mut self, token: AccountId, paused: bool) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        let mut p = self.params.get(&token).unwrap_or_default();
        p.paused = paused;
        self.params.insert(&token, &p);
    }

    #[payable]
    pub fn add_settler(&mut self, account: AccountId) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        self.settlers.insert(&account);
    }

    #[payable]
    pub fn remove_settler(&mut self, account: AccountId) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        self.settlers.remove(&account);
    }

    #[payable]
    pub fn allow_token(&mut self, token: AccountId, allowed: bool) {
        self.assert_owner_or_admin();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        if allowed {
            self.allow_tokens.insert(&token);
        } else {
            self.allow_tokens.remove(&token);
        }
    }

    #[payable]
    pub fn add_admin(&mut self, account: AccountId) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        self.admins.insert(&account);
    }

    #[payable]
    pub fn remove_admin(&mut self, account: AccountId) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        require!(account != self.owner, "owner is always admin");
        self.admins.remove(&account);
    }

    /// Owner can credit user balances (principal or winnings)
    #[payable]
    pub fn add_to_user_balance(
        &mut self,
        user: AccountId,
        token: AccountId,
        amount: U128,
        is_winnings: bool,
    ) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        require!(self.allow_tokens.contains(&token), "token not allowed");
        require!(
            self.storage_registry.contains(&user),
            "user must register with storage_deposit first"
        );

        let k = key(&token, &user);
        let mut b = self.balances.get(&k).unwrap_or_default();
        let a = amount.0;

        if is_winnings {
            b.winnings = b.winnings.saturating_add(a);
            env::log_str(&format!(
                "AddWinnings {{ user: {}, token: {}, amount: {} }}",
                user, token, a
            ));
        } else {
            b.principal = b.principal.saturating_add(a);
            env::log_str(&format!(
                "AddPrincipal {{ user: {}, token: {}, amount: {} }}",
                user, token, a
            ));
        }

        self.balances.insert(&k, &b);
    }

    #[init(ignore_state)]
    pub fn migrate() -> Self {
        let legacy: LegacyEscrowLedger =
            env::state_read().expect("State does not exist, call new to initialize");
        require!(
            env::predecessor_account_id() == legacy.owner,
            "only owner can migrate"
        );

        let LegacyEscrowLedger {
            owner,
            balances,
            house_pool,
            fee_vault,
            params,
            settlers,
            used_nonces,
            allow_tokens,
            storage_registry,
        } = legacy;

        let mut contract = Self {
            owner,
            balances,
            house_pool,
            fee_vault,
            params,
            settlers,
            used_nonces,
            allow_tokens,
            storage_registry,
            admins: UnorderedSet::new(StorageKey::Admins),
        };
        contract.admins.insert(&contract.owner);
        env::state_write(&contract);
        contract
    }

    #[payable]
    pub fn sweep_fees(&mut self, token: AccountId, to: AccountId, amount: U128) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        let a = amount.0;
        let mut vault = self.fee_vault.get(&token).unwrap_or(0);
        require!(vault >= a, "insufficient fee vault");
        vault -= a;
        self.fee_vault.insert(&token, &vault);
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(to, U128(a), None)
            .then(
                ext_self::ext(env::current_account_id())
                    .with_static_gas(GAS_FOR_RESOLVE_TRANSFER)
                    .resolve_sweep_fees(token, U128(a)),
            );
    }

    #[payable]
    pub fn withdraw_from_pool(&mut self, token: AccountId, to: AccountId, amount: U128) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        let a = amount.0;
        let mut pool = self.house_pool.get(&token).unwrap_or(0);
        require!(pool >= a, "insufficient house pool");
        pool -= a;
        self.house_pool.insert(&token, &pool);
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(to, U128(a), None)
            .then(
                ext_self::ext(env::current_account_id())
                    .with_static_gas(GAS_FOR_RESOLVE_TRANSFER)
                    .resolve_withdraw_pool(token, U128(a)),
            );
    }

    /* ===================== Core flows ===================== */

    /// NEP-141 deposit path. Accept two msg values:
    /// - "principal" default: credit user principal
    /// - "pool": add to house pool
    /// Any other msg is treated as "principal".
    #[allow(unused_variables)]
    pub fn ft_on_transfer(
        &mut self,
        sender_id: AccountId,
        amount: U128,
        msg: String,
    ) -> PromiseOrValue<U128> {
        let token = env::predecessor_account_id();
        require!(self.allow_tokens.contains(&token), "token not allowed");
        require!(
            self.storage_registry.contains(&sender_id),
            "register with storage_deposit first"
        );
        let a = amount.0;
        if msg.trim() == "pool" {
            let mut pool = self.house_pool.get(&token).unwrap_or(0);
            pool = pool.saturating_add(a);
            self.house_pool.insert(&token, &pool);
            env::log_str(&format!(
                "DepositPool {{ token: {}, amount: {} }}",
                token, a
            ));
        } else {
            let k = key(&token, &sender_id);
            let mut b = self.balances.get(&k).unwrap_or_default();
            b.principal = b.principal.saturating_add(a);
            self.balances.insert(&k, &b);
            env::log_str(&format!(
                "DepositPrincipal {{ user: {}, token: {}, amount: {} }}",
                sender_id, token, a
            ));
        }
        // Return 0 to accept all tokens
        PromiseOrValue::Value(U128(0))
    }

    /// Backend settlement. Only whitelisted settlers.
    /// fee applies to winnings only.
    #[payable]
    pub fn settle_bet(
        &mut self,
        user: AccountId,
        token: AccountId,
        gross_win: U128,
        gross_loss: U128,
        bet_id: String,
        nonce: U128,
        game_id: Option<String>,
    ) {
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        self.assert_settler();
        require!(self.allow_tokens.contains(&token), "token not allowed");
        let p = self.params.get(&token).unwrap_or_default();
        require!(!p.paused, "token paused");
        let n = nonce.0;
        require!(!self.used_nonces.contains(&n), "nonce already used");
        self.used_nonces.insert(&n);

        let mut pool = self.house_pool.get(&token).unwrap_or(0);
        let mut vault = self.fee_vault.get(&token).unwrap_or(0);
        let k = key(&token, &user);
        let mut b = self.balances.get(&k).unwrap_or_default();

        let win = gross_win.0;
        let loss = gross_loss.0;
        require!(!(win > 0 && loss > 0), "win and loss cannot both be positive");

        if loss > 0 {
            // move from principal to house pool
            require!(b.principal >= loss, "insufficient principal for loss");
            b.principal -= loss;
            pool = pool.saturating_add(loss);
            // no fee on losses
        } else if win > 0 {
            // fee on winnings
            let fee = win.saturating_mul(p.fee_bps_winnings as u128) / BASIS_POINTS;
            let payout = win.saturating_sub(fee);

            // cap relative to pool
            if p.max_payout_bps_of_pool > 0 {
                let max = pool.saturating_mul(p.max_payout_bps_of_pool as u128) / BASIS_POINTS;
                require!(payout <= max, "payout exceeds pool cap");
            }
            require!(pool >= payout, "pool underflow");
            pool -= payout;

            b.winnings = b.winnings.saturating_add(payout);
            vault = vault.saturating_add(fee);
        } else {
            // no-op settlement still burns nonce to prevent replay
        }

        self.house_pool.insert(&token, &pool);
        self.fee_vault.insert(&token, &vault);
        self.balances.insert(&k, &b);

        env::log_str(&format!(
            "Settle {{ bet_id: {}, user: {}, token: {}, win: {}, loss: {}, pool_after: {} }}",
            bet_id, user, token, win, loss, pool
        ));
    }

    /// User withdraws only winnings.
    #[payable]
    pub fn withdraw_winnings(
        &mut self,
        token: AccountId,
        amount: U128,
        to: Option<AccountId>,
    ) {
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        let caller = env::predecessor_account_id();
        let balance_key = key(&token, &caller);
        let mut b = self.balances.get(&balance_key).unwrap_or_default();
        let a = amount.0;
        require!(b.winnings >= a, "insufficient winnings");
        b.winnings -= a;
        self.balances.insert(&balance_key, &b);

        let receiver = to.unwrap_or_else(|| caller.clone());
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(receiver, U128(a), None)
            .then(
                ext_self::ext(env::current_account_id())
                    .with_static_gas(GAS_FOR_RESOLVE_TRANSFER)
                    .resolve_withdraw_winnings(token.clone(), caller.clone(), U128(a)),
            );
        env::log_str(&format!(
            "Withdraw {{ user: {}, token: {}, amount: {} }}",
            caller, token, a
        ));
    }

    #[payable]
    pub fn withdraw_principal(
        &mut self,
        token: AccountId,
        amount: U128,
        to: Option<AccountId>,
    ) {
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        let caller = env::predecessor_account_id();
        let balance_key = key(&token, &caller);
        let mut b = self.balances.get(&balance_key).unwrap_or_default();
        let a = amount.0;
        require!(b.principal >= a, "insufficient principal");
        b.principal -= a;
        self.balances.insert(&balance_key, &b);

        let receiver = to.unwrap_or_else(|| caller.clone());
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(receiver, U128(a), None)
            .then(
                ext_self::ext(env::current_account_id())
                    .with_static_gas(GAS_FOR_RESOLVE_TRANSFER)
                    .resolve_withdraw_principal(token.clone(), caller.clone(), U128(a)),
            );
        env::log_str(&format!(
            "Withdraw {{ user: {}, token: {}, amount: {} }}",
            caller, token, a
        ));
    }

    /// Admin force withdraw: withdraw all balances (principal + winnings) for a specific user
    /// Only owner can call this. Useful for migration or emergency withdrawals.
    #[payable]
    pub fn admin_force_withdraw_for_user(
        &mut self,
        token: AccountId,
        user: AccountId,
        to: Option<AccountId>,
    ) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        require!(self.allow_tokens.contains(&token), "token not allowed");

        let balance_key = key(&token, &user);
        let mut b = self.balances.get(&balance_key).unwrap_or_default();
        
        let total = b.principal.saturating_add(b.winnings);
        require!(total > 0, "user has no balance");

        // Zero out both balances
        let principal = b.principal;
        let winnings = b.winnings;
        b.principal = 0;
        b.winnings = 0;
        self.balances.insert(&balance_key, &b);

        let receiver = to.unwrap_or_else(|| user.clone());
        
        // Transfer total amount
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(receiver.clone(), U128(total), None)
            .then(
                ext_self::ext(env::current_account_id())
                    .with_static_gas(GAS_FOR_RESOLVE_TRANSFER)
                    .resolve_admin_force_withdraw(token.clone(), user.clone(), U128(principal), U128(winnings)),
            );
        
        env::log_str(&format!(
            "AdminForceWithdraw {{ user: {}, token: {}, principal: {}, winnings: {}, total: {}, to: {} }}",
            user, token, principal, winnings, total, receiver
        ));
    }

    /// Admin batch force withdraw: process multiple users at once
    /// Processes up to 10 users per call to stay within gas limits
    #[payable]
    pub fn admin_force_withdraw_batch(
        &mut self,
        token: AccountId,
        users: Vec<AccountId>,
        to: Option<AccountId>,
    ) {
        self.assert_owner();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        require!(self.allow_tokens.contains(&token), "token not allowed");
        require!(users.len() <= 10, "max 10 users per batch");

        for user in users {
            let balance_key = key(&token, &user);
            let mut b = self.balances.get(&balance_key).unwrap_or_default();
            
            let total = b.principal.saturating_add(b.winnings);
            if total == 0 {
                continue; // Skip users with no balance
            }

            let principal = b.principal;
            let winnings = b.winnings;
            b.principal = 0;
            b.winnings = 0;
            self.balances.insert(&balance_key, &b);

            let receiver = to.as_ref().unwrap_or(&user).clone();
            
            ext_ft::ext(token.clone())
                .with_attached_deposit(ONE_YOCTO)
                .with_static_gas(GAS_FOR_FT_TRANSFER)
                .ft_transfer(receiver, U128(total), None);
            
            env::log_str(&format!(
                "AdminForceWithdrawBatch {{ user: {}, token: {}, total: {} }}",
                user, token, total
            ));
        }
    }

    #[private]
    pub fn resolve_withdraw_winnings(
        &mut self,
        token: AccountId,
        caller: AccountId,
        amount: U128,
    ) {
        let failed = if env::promise_results_count() == 0 {
            true
        } else {
            !matches!(env::promise_result(0), PromiseResult::Successful(_))
        };
        if failed {
            let balance_key = key(&token, &caller);
            let mut b = self.balances.get(&balance_key).unwrap_or_default();
            b.winnings = b.winnings.saturating_add(amount.0);
            self.balances.insert(&balance_key, &b);
            env::log_str(&format!(
                "WithdrawReverted {{ user: {}, token: {}, amount: {} }}",
                caller,
                token,
                amount.0
            ));
        }
    }

    #[private]
    pub fn resolve_withdraw_principal(
        &mut self,
        token: AccountId,
        caller: AccountId,
        amount: U128,
    ) {
        let failed = if env::promise_results_count() == 0 {
            true
        } else {
            !matches!(env::promise_result(0), PromiseResult::Successful(_))
        };
        if failed {
            let balance_key = key(&token, &caller);
            let mut b = self.balances.get(&balance_key).unwrap_or_default();
            b.principal = b.principal.saturating_add(amount.0);
            self.balances.insert(&balance_key, &b);
            env::log_str(&format!(
                "WithdrawReverted {{ user: {}, token: {}, amount: {} }}",
                caller,
                token,
                amount.0
            ));
        }
    }

    #[private]
    pub fn resolve_sweep_fees(&mut self, token: AccountId, amount: U128) {
        let failed = if env::promise_results_count() == 0 {
            true
        } else {
            !matches!(env::promise_result(0), PromiseResult::Successful(_))
        };
        if failed {
            let mut vault = self.fee_vault.get(&token).unwrap_or(0);
            vault = vault.saturating_add(amount.0);
            self.fee_vault.insert(&token, &vault);
            env::log_str(&format!(
                "SweepReverted {{ token: {}, amount: {} }}",
                token,
                amount.0
            ));
        }
    }

    #[private]
    pub fn resolve_withdraw_pool(&mut self, token: AccountId, amount: U128) {
        let failed = if env::promise_results_count() == 0 {
            true
        } else {
            !matches!(env::promise_result(0), PromiseResult::Successful(_))
        };
        if failed {
            let mut pool = self.house_pool.get(&token).unwrap_or(0);
            pool = pool.saturating_add(amount.0);
            self.house_pool.insert(&token, &pool);
            env::log_str(&format!(
                "WithdrawPoolReverted {{ token: {}, amount: {} }}",
                token,
                amount.0
            ));
        }
    }

    #[private]
    pub fn resolve_admin_force_withdraw(
        &mut self,
        token: AccountId,
        user: AccountId,
        principal: U128,
        winnings: U128,
    ) {
        let failed = if env::promise_results_count() == 0 {
            true
        } else {
            !matches!(env::promise_result(0), PromiseResult::Successful(_))
        };
        if failed {
            // Revert: restore balances if transfer failed
            let balance_key = key(&token, &user);
            let mut b = self.balances.get(&balance_key).unwrap_or_default();
            b.principal = b.principal.saturating_add(principal.0);
            b.winnings = b.winnings.saturating_add(winnings.0);
            self.balances.insert(&balance_key, &b);
            env::log_str(&format!(
                "AdminForceWithdrawReverted {{ user: {}, token: {}, principal: {}, winnings: {} }}",
                user, token, principal.0, winnings.0
            ));
        }
    }

    /* ===================== Internal helpers ===================== */
    fn sum_user_balances(&self, token: &AccountId) -> (u128, u128) {
        // This is a hint view. A full sum would require tracking aggregates on write.
        // For production, maintain running totals instead of scanning keys.
        // Here we return zeros to avoid heavy iteration on chain.
        (0, 0)
    }

    fn assert_owner(&self) {
        require!(env::predecessor_account_id() == self.owner, "only owner");
    }

    fn assert_owner_or_admin(&self) {
        let caller = env::predecessor_account_id();
        if caller == self.owner {
            return;
        }
        require!(self.admins.contains(&caller), "only owner or admin");
    }

    fn assert_settler(&self) {
        require!(self.settlers.contains(&env::predecessor_account_id()), "only settler");
    }
}

/* ===================== FT interface ===================== */
#[near_sdk::ext_contract(ext_ft)]
trait FungibleToken {
    fn ft_transfer(&mut self, receiver_id: AccountId, amount: U128, memo: Option<String>);
}

#[near_sdk::ext_contract(ext_self)]
trait EscrowLedgerCallbacks {
    fn resolve_withdraw_winnings(&mut self, token: AccountId, caller: AccountId, amount: U128);
    fn resolve_withdraw_principal(&mut self, token: AccountId, caller: AccountId, amount: U128);
    fn resolve_sweep_fees(&mut self, token: AccountId, amount: U128);
    fn resolve_withdraw_pool(&mut self, token: AccountId, amount: U128);
    fn resolve_admin_force_withdraw(&mut self, token: AccountId, user: AccountId, principal: U128, winnings: U128);
}

/* ===================== Utilities ===================== */
fn key(token: &AccountId, user: &AccountId) -> Vec<u8> {
    let mut v = Vec::with_capacity(token.as_bytes().len() + 1 + user.as_bytes().len());
    v.extend_from_slice(token.as_bytes());
    v.push(0x1f);
    v.extend_from_slice(user.as_bytes());
    v
}
