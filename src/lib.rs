// src/lib.rs
use borsh::{BorshDeserialize, BorshSerialize};
use std::collections::HashMap;
use near_sdk::collections::{LookupMap, LookupSet, UnorderedSet};
use near_sdk::json_types::U128;
use near_sdk::{
    env, near_bindgen, require, AccountId, BorshStorageKey, PanicOnDefault, Promise, PromiseOrValue,
    Gas, PromiseResult, NearToken,
};
use near_sdk::serde::{Deserialize, Serialize};
use schemars::JsonSchema;

const GAS_FOR_FT_TRANSFER: Gas = Gas::from_tgas(10); // 10 Tgas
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
    SumPrincipal,
    SumWinnings,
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
            fee_bps_winnings: 200, // 2%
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

    sum_principal: LookupMap<AccountId, u128>,
    sum_winnings: LookupMap<AccountId, u128>,
}

#[derive(BorshDeserialize, BorshSerialize)]
struct LegacyEscrowLedgerV0 {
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

#[derive(BorshDeserialize, BorshSerialize)]
struct LegacyEscrowLedgerV1 {
    owner: AccountId,
    balances: LookupMap<Vec<u8>, Balances>,
    house_pool: LookupMap<AccountId, u128>,
    fee_vault: LookupMap<AccountId, u128>,
    params: LookupMap<AccountId, Params>,
    settlers: UnorderedSet<AccountId>,
    used_nonces: LookupSet<u128>,
    allow_tokens: UnorderedSet<AccountId>,
    storage_registry: LookupSet<AccountId>,
    admins: UnorderedSet<AccountId>,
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
            sum_principal: LookupMap::new(StorageKey::SumPrincipal),
            sum_winnings: LookupMap::new(StorageKey::SumWinnings),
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
        self.assert_owner_or_admin();
        require!(env::attached_deposit() == ONE_YOCTO, "attach 1 yocto");
        self.settlers.insert(&account);
    }

    #[payable]
    pub fn remove_settler(&mut self, account: AccountId) {
        self.assert_owner_or_admin();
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

    #[init(ignore_state)]
    pub fn migrate() -> Self {
        let legacy: LegacyEscrowLedgerV0 =
            env::state_read().expect("State does not exist, call new to initialize");
        require!(
            env::predecessor_account_id() == legacy.owner,
            "only owner can migrate"
        );

        let LegacyEscrowLedgerV0 {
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
            sum_principal: LookupMap::new(StorageKey::SumPrincipal),
            sum_winnings: LookupMap::new(StorageKey::SumWinnings),
        };
        contract.admins.insert(&contract.owner);
        contract.rebuild_totals_from_balances();
        env::state_write(&contract);
        contract
    }

    #[init(ignore_state)]
    pub fn migrate_totals() -> Self {
        let legacy: LegacyEscrowLedgerV1 =
            env::state_read().expect("State does not exist, call new to initialize");
        require!(
            env::predecessor_account_id() == legacy.owner,
            "only owner can migrate"
        );

        let LegacyEscrowLedgerV1 {
            owner,
            balances,
            house_pool,
            fee_vault,
            params,
            settlers,
            used_nonces,
            allow_tokens,
            storage_registry,
            admins,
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
            admins,
            sum_principal: LookupMap::new(StorageKey::SumPrincipal),
            sum_winnings: LookupMap::new(StorageKey::SumWinnings),
        };
        contract.rebuild_totals_from_balances();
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
            .ft_transfer(to, U128(a), None);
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
            self.add_sum_principal(&token, a);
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
            self.sub_sum_principal(&token, loss);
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
            self.add_sum_winnings(&token, payout);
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
        let mut b = self.balances.get(&key(&token, &caller)).unwrap_or_default();
        let a = amount.0;
        require!(b.winnings >= a, "insufficient winnings");
        b.winnings -= a;
        self.sub_sum_winnings(&token, a);
        self.balances.insert(&key(&token, &caller), &b);

        let receiver = to.unwrap_or_else(|| caller.clone());
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(receiver, U128(a), None);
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
        let mut b = self.balances.get(&key(&token, &caller)).unwrap_or_default();
        let a = amount.0;
        require!(b.principal >= a, "insufficient principal");
        b.principal -= a;
        self.sub_sum_principal(&token, a);
        self.balances.insert(&key(&token, &caller), &b);

        let receiver = to.unwrap_or_else(|| caller.clone());
        ext_ft::ext(token.clone())
            .with_attached_deposit(ONE_YOCTO)
            .with_static_gas(GAS_FOR_FT_TRANSFER)
            .ft_transfer(receiver, U128(a), None);
        env::log_str(&format!(
            "Withdraw {{ user: {}, token: {}, amount: {} }}",
            caller, token, a
        ));
    }

    /* ===================== Internal helpers ===================== */
    fn sum_user_balances(&self, token: &AccountId) -> (u128, u128) {
        (
            self.sum_principal.get(token).unwrap_or(0),
            self.sum_winnings.get(token).unwrap_or(0),
        )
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

    fn add_sum_principal(&mut self, token: &AccountId, amount: u128) {
        if amount == 0 {
            return;
        }
        let mut total = self.sum_principal.get(token).unwrap_or(0);
        total = total.saturating_add(amount);
        self.sum_principal.insert(token, &total);
    }

    fn sub_sum_principal(&mut self, token: &AccountId, amount: u128) {
        if amount == 0 {
            return;
        }
        let mut total = self.sum_principal.get(token).unwrap_or(0);
        if total < amount {
            self.rebuild_totals_from_balances();
            total = self.sum_principal.get(token).unwrap_or(0);
        }
        require!(total >= amount, "sum principal underflow");
        total -= amount;
        if total == 0 {
            self.sum_principal.remove(token);
        } else {
            self.sum_principal.insert(token, &total);
        }
    }

    fn add_sum_winnings(&mut self, token: &AccountId, amount: u128) {
        if amount == 0 {
            return;
        }
        let mut total = self.sum_winnings.get(token).unwrap_or(0);
        total = total.saturating_add(amount);
        self.sum_winnings.insert(token, &total);
    }

    fn sub_sum_winnings(&mut self, token: &AccountId, amount: u128) {
        if amount == 0 {
            return;
        }
        let mut total = self.sum_winnings.get(token).unwrap_or(0);
        if total < amount {
            self.rebuild_totals_from_balances();
            total = self.sum_winnings.get(token).unwrap_or(0);
        }
        require!(total >= amount, "sum winnings underflow");
        total -= amount;
        if total == 0 {
            self.sum_winnings.remove(token);
        } else {
            self.sum_winnings.insert(token, &total);
        }
    }

    fn rebuild_totals_from_balances(&mut self) {
        let existing_principal_tokens: Vec<AccountId> =
            self.sum_principal.iter().map(|(token, _)| token).collect();
        for token in existing_principal_tokens {
            self.sum_principal.remove(&token);
        }
        let existing_winnings_tokens: Vec<AccountId> =
            self.sum_winnings.iter().map(|(token, _)| token).collect();
        for token in existing_winnings_tokens {
            self.sum_winnings.remove(&token);
        }

        let mut aggregates: HashMap<AccountId, (u128, u128)> = HashMap::new();
        for (raw_key, balances) in self.balances.iter() {
            if balances.principal == 0 && balances.winnings == 0 {
                continue;
            }
            let token = decode_token_from_compound_key(&raw_key);
            let entry = aggregates.entry(token).or_insert((0, 0));
            entry.0 = entry.0.saturating_add(balances.principal);
            entry.1 = entry.1.saturating_add(balances.winnings);
        }

        for (token, (principal, winnings)) in aggregates {
            if principal > 0 {
                self.sum_principal.insert(&token, &principal);
            } else {
                self.sum_principal.remove(&token);
            }

            if winnings > 0 {
                self.sum_winnings.insert(&token, &winnings);
            } else {
                self.sum_winnings.remove(&token);
            }
        }
    }
}

/* ===================== FT interface ===================== */
#[near_sdk::ext_contract(ext_ft)]
trait FungibleToken {
    fn ft_transfer(&mut self, receiver_id: AccountId, amount: U128, memo: Option<String>);
}

/* ===================== Utilities ===================== */
fn key(token: &AccountId, user: &AccountId) -> Vec<u8> {
    let mut v = Vec::with_capacity(token.as_bytes().len() + 1 + user.as_bytes().len());
    v.extend_from_slice(token.as_bytes());
    v.push(0x1f);
    v.extend_from_slice(user.as_bytes());
    v
}

fn decode_token_from_compound_key(raw: &[u8]) -> AccountId {
    let sep = raw
        .iter()
        .position(|&b| b == 0x1f)
        .expect("compound key missing separator");
    let token_bytes = &raw[..sep];
    let token_str = String::from_utf8(token_bytes.to_vec()).expect("invalid token account id");
    AccountId::new_unchecked(token_str)
}
