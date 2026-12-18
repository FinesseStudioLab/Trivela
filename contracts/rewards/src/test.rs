//! Tests for the Trivela rewards contract.

extern crate std;

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{symbol_short, vec, Address, Env, IntoVal};
use soroban_sdk::{BytesN, Vec as SdkVec};
use std::vec::Vec as StdVec;
use trivela_campaign_contract::{CampaignContract, CampaignContractClient, Error as CampaignError};

fn seed_users(env: &Env, count: usize) -> StdVec<Address> {
    let mut users = StdVec::new();
    for _ in 0..count {
        users.push(Address::generate(env));
    }
    users
}

/// Generate a deterministic ed25519 keypair for multisig tests, keyed by a
/// single seed byte so each co-admin gets a distinct key.
fn gen_keypair(seed: u8) -> SigningKey {
    let bytes = [seed; 32];
    SigningKey::from_bytes(&bytes)
}

fn sign_op(
    env: &Env,
    signing_key: &SigningKey,
    op: u32,
    nonce: u64,
    args_hash: &BytesN<32>,
) -> BytesN<64> {
    let mut buf = [0u8; 44];
    buf[0..4].copy_from_slice(&op.to_be_bytes());
    buf[4..12].copy_from_slice(&nonce.to_be_bytes());
    buf[12..44].copy_from_slice(&args_hash.to_array());
    let sig = signing_key.sign(&buf);
    BytesN::from_array(env, &sig.to_bytes())
}

#[test]
fn test_balance_empty() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    assert_eq!(client.balance(&user), 0);
}

#[test]
fn test_credit_and_balance_emits_event() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    let new_balance = client.credit(&admin, &user, &100);

    assert_eq!(new_balance, 100);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![
                    &env,
                    CREDIT_EVENT.into_val(&env),
                    user.clone().into_val(&env)
                ],
                100u64.into_val(&env)
            )
        ]
    );
    assert_eq!(client.balance(&user), 100);
}

#[test]
fn test_claim_emits_event_and_updates_total_claimed() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.credit(&admin, &user, &100);
    let new_balance = client.claim(&user, &40);

    assert_eq!(new_balance, 60);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![&env, CLAIM_EVENT.into_val(&env), user.into_val(&env)],
                40u64.into_val(&env)
            )
        ]
    );
    assert_eq!(client.balance(&user), 60);
    assert_eq!(client.total_claimed(), 40);
}

#[test]
fn test_metadata() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let name = symbol_short!("MyReward");
    let symbol = symbol_short!("REW");

    client.initialize(&admin, &name, &symbol);

    let metadata = client.metadata();
    assert_eq!(metadata.0, name);
    assert_eq!(metadata.1, symbol);
}

#[test]
fn test_claim_more_than_balance_errors() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    let result = client.try_claim(&user, &1);
    assert!(result.is_err());
    assert_eq!(client.balance(&user), 0);
}

// ── Minimum claim amount (issue #321) ──────────────────────────────────────

#[test]
fn test_claim_below_minimum_rejected() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.credit(&admin, &user, &100);
    client.set_min_claim(&admin, &10);

    let result = client.try_claim(&user, &5);
    assert_eq!(result, Err(Ok(Error::BelowMinClaim)));
    assert_eq!(client.balance(&user), 100);
}

#[test]
fn test_claim_exactly_at_minimum_succeeds() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.credit(&admin, &user, &100);
    client.set_min_claim(&admin, &10);

    let new_balance = client.claim(&user, &10);
    assert_eq!(new_balance, 90);
}

#[test]
fn test_admin_can_update_min_claim() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    assert_eq!(client.min_claim(), 0);

    client.set_min_claim(&admin, &50);
    assert_eq!(client.min_claim(), 50);

    client.set_min_claim(&admin, &0);
    assert_eq!(client.min_claim(), 0);
}

#[test]
fn test_min_claim_zero_disables_check() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.credit(&admin, &user, &100);
    // min_claim defaults to 0 (disabled) -- even a 1-point claim must succeed.
    let new_balance = client.claim(&user, &1);
    assert_eq!(new_balance, 99);
}

#[test]
fn test_batch_credit() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user_a = Address::generate(&env);
    let user_b = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    let recipients = vec![&env, (user_a.clone(), 50u64), (user_b.clone(), 75u64)];
    client.batch_credit(&admin, &recipients);

    assert_eq!(client.balance(&user_a), 50);
    assert_eq!(client.balance(&user_b), 75);
}

#[test]
fn test_batch_credit_updates_total_supply() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user_a = Address::generate(&env);
    let user_b = Address::generate(&env);
    env.mock_all_auths();

    client.credit(&creditor, &user_a, &100);
    let recipients = vec![&env, (user_a.clone(), 50u64), (user_b.clone(), 75u64)];
    client.batch_credit(&creditor, &recipients);

    assert_eq!(client.balance(&user_a), 150);
    assert_eq!(client.balance(&user_b), 75);
    // TOTAL_SUPPLY must equal the sum of balances (#1021, formal model in contracts/rewards/formal).
    assert_eq!(client.total_supply(), 225);
}

#[test]
fn test_batch_credit_duplicate_recipient_is_credited_in_full() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user = Address::generate(&env);
    env.mock_all_auths();

    let recipients = vec![&env, (user.clone(), 30u64), (user.clone(), 20u64)];
    client.batch_credit(&creditor, &recipients);

    assert_eq!(client.balance(&user), 50);
    assert_eq!(client.total_supply(), 50);
}

#[test]
fn test_batch_credit_is_atomic_when_total_supply_would_overflow() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let funded = Address::generate(&env);
    let fresh = Address::generate(&env);
    env.mock_all_auths();

    client.credit(&creditor, &funded, &u64::MAX);

    // `fresh`'s own balance would not overflow, but the supply would.
    let recipients = vec![&env, (fresh.clone(), 1u64)];
    let result = client.try_batch_credit(&creditor, &recipients);

    assert!(result.is_err());
    assert_eq!(client.balance(&fresh), 0);
    assert_eq!(client.total_supply(), u64::MAX);
}

#[test]
fn test_total_supply_equals_sum_of_balances_across_mixed_operations() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let a = Address::generate(&env);
    let b = Address::generate(&env);
    let c = Address::generate(&env);
    env.mock_all_auths();

    client.credit(&creditor, &a, &1_000);
    client.batch_credit(
        &creditor,
        &vec![&env, (b.clone(), 400u64), (c.clone(), 250u64), (a.clone(), 100u64)],
    );
    client.claim(&a, &300);
    client.admin_transfer(&admin, &b, &c, &150);
    client.claim(&c, &50);

    let sum = client.balance(&a) + client.balance(&b) + client.balance(&c);
    assert_eq!(client.total_supply(), sum);
    assert_eq!(client.total_supply(), 1_000 + 400 + 250 + 100 - 300 - 50);
}

#[test]
fn test_credit_overflow_errors() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_max_credit_per_call(&admin, &0);
    client.credit(&admin, &user, &u64::MAX);

    let result = client.try_credit(&admin, &user, &1);
    assert!(result.is_err());
    assert_eq!(client.balance(&user), u64::MAX);
}

#[test]
fn test_admin_settings_emit_events() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_max_credit_per_call(&admin, &500);
    assert_eq!(client.max_credit_per_call(), 500);
    client.set_campaign_multiplier(&admin, &42u64, &12_500u32);

    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![
                    &env,
                    CAMPAIGN_MULTIPLIER_EVENT.into_val(&env),
                    42u64.into_val(&env)
                ],
                12_500u32.into_val(&env)
            )
        ]
    );
}

#[test]
fn test_batch_credit_is_atomic_on_overflow() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user_a = Address::generate(&env);
    let user_b = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_max_credit_per_call(&admin, &0);
    // Only user_b is funded: crediting user_a as well would push total_supply
    // past u64::MAX during setup (conservation invariant, issue #1021) instead
    // of overflowing user_b's balance in the batch under test.
    client.credit(&admin, &user_b, &u64::MAX);

    // user_a's +15 is staged first, then user_b's +1 overflows — nothing at all
    // may be written.
    let recipients = vec![&env, (user_a.clone(), 15u64), (user_b.clone(), 1u64)];
    let result = client.try_batch_credit(&admin, &recipients);

    assert!(result.is_err());
    assert_eq!(client.balance(&user_a), 0);
    assert_eq!(client.balance(&user_b), u64::MAX);
}

#[test]
fn test_uninitialized_access_returns_defaults() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let user = Address::generate(&env);

    assert_eq!(
        client.metadata(),
        (symbol_short!("Trivela"), symbol_short!("TVL"))
    );
    assert_eq!(client.balance(&user), 0);
    assert_eq!(client.total_claimed(), 0);
}

#[test]
fn test_credit_respects_max_per_call() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_max_credit_per_call(&admin, &100);

    let result = client.try_credit(&admin, &user, &101);
    assert_eq!(result, Err(Ok(Error::CreditLimitExceeded)));
    assert_eq!(client.balance(&user), 0);
}

#[test]
fn test_paused_blocks_credit_and_claim_with_clear_error() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_paused(&admin, &0, &true, &Vec::new(&env));

    assert_eq!(
        client.try_credit(&admin, &user, &10),
        Err(Ok(Error::ContractPaused))
    );
    assert_eq!(client.try_claim(&user, &1), Err(Ok(Error::ContractPaused)));
}

// Symbol mirrors `REGISTER_EVENT` in the campaign contract; redeclared here
// because that constant is module-private.
const CAMPAIGN_REGISTER_EVENT: soroban_sdk::Symbol = symbol_short!("register");

#[test]
fn test_campaign_rewards_integration_flow() {
    let env = Env::default();

    let campaign_id = env.register_contract(None, CampaignContract);
    let campaign = CampaignContractClient::new(&env, &campaign_id);

    let rewards_id = env.register_contract(None, RewardsContract);
    let rewards = RewardsContractClient::new(&env, &rewards_id);

    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    campaign.initialize(&admin);
    rewards.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();

    // 1) Register the user in the campaign contract and assert the register
    //    event was emitted with the expected topics + data. The event log
    //    reflects only the most recent invocation, so we check it before
    //    any further reads.
    let dummy_leaf: BytesN<32> = BytesN::from_array(&env, &[0u8; 32]);
    let empty_proof: SdkVec<BytesN<32>> = SdkVec::new(&env);
    assert!(campaign.register(&user, &dummy_leaf, &empty_proof, &None, &None));
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                campaign_id.clone(),
                vec![
                    &env,
                    CAMPAIGN_REGISTER_EVENT.into_val(&env),
                    user.clone().into_val(&env)
                ],
                ().into_val(&env)
            )
        ]
    );
    assert!(campaign.is_participant(&user));
    assert_eq!(campaign.get_participant_count(), 1);

    // 2) Credit points in the rewards contract and assert the credit event.
    rewards.credit(&admin, &user, &120);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                rewards_id.clone(),
                vec![
                    &env,
                    CREDIT_EVENT.into_val(&env),
                    user.clone().into_val(&env)
                ],
                120u64.into_val(&env)
            )
        ]
    );
    assert_eq!(rewards.balance(&user), 120);

    // 3) Claim a portion and assert the claim event + final balances.
    rewards.claim(&user, &70);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                rewards_id,
                vec![
                    &env,
                    CLAIM_EVENT.into_val(&env),
                    user.clone().into_val(&env)
                ],
                70u64.into_val(&env)
            )
        ]
    );
    assert_eq!(rewards.balance(&user), 50);
    assert_eq!(rewards.total_claimed(), 70);
}

/// Multi-user end-to-end flow: two participants register, both are credited
/// (one with a campaign multiplier), and both claim part of their balance.
/// Checks final per-user balances, the global `total_claimed`, and that the
/// credit events for both users land in the same invocation's event log
/// when batched.
#[test]
fn test_campaign_rewards_integration_multi_user() {
    let env = Env::default();

    let campaign_id = env.register_contract(None, CampaignContract);
    let campaign = CampaignContractClient::new(&env, &campaign_id);
    let rewards_id = env.register_contract(None, RewardsContract);
    let rewards = RewardsContractClient::new(&env, &rewards_id);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    campaign.initialize(&admin);
    rewards.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();

    let dummy_leaf: BytesN<32> = BytesN::from_array(&env, &[0u8; 32]);
    let empty_proof: SdkVec<BytesN<32>> = SdkVec::new(&env);

    // Both users register.
    assert!(campaign.register(&alice, &dummy_leaf, &empty_proof, &None, &None));
    assert!(campaign.register(&bob, &dummy_leaf, &empty_proof, &None, &None));
    assert_eq!(campaign.get_participant_count(), 2);

    // Configure a 1.5x multiplier for campaign 7 and credit Alice through it.
    let campaign_seven: u64 = 7;
    rewards.set_campaign_multiplier(&admin, &campaign_seven, &15_000u32);
    let alice_balance = rewards.credit_for_campaign(&admin, &alice, &campaign_seven, &200);
    assert_eq!(alice_balance, 300); // 200 * 1.5

    // Bob is credited via a batch alongside Alice — verify the batch emits
    // a credit event for each recipient in order.
    let recipients = vec![&env, (alice.clone(), 50u64), (bob.clone(), 80u64)];
    rewards.batch_credit(&admin, &recipients);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                rewards_id.clone(),
                vec![
                    &env,
                    CREDIT_EVENT.into_val(&env),
                    alice.clone().into_val(&env)
                ],
                50u64.into_val(&env)
            ),
            (
                rewards_id.clone(),
                vec![
                    &env,
                    CREDIT_EVENT.into_val(&env),
                    bob.clone().into_val(&env)
                ],
                80u64.into_val(&env)
            )
        ]
    );

    assert_eq!(rewards.balance(&alice), 350);
    assert_eq!(rewards.balance(&bob), 80);

    // Both users claim, total_claimed accumulates correctly.
    rewards.claim(&alice, &100);
    rewards.claim(&bob, &30);
    assert_eq!(rewards.balance(&alice), 250);
    assert_eq!(rewards.balance(&bob), 50);
    assert_eq!(rewards.total_claimed(), 130);
}

/// Verifies the campaign time-window gates the on-chain registration step
/// of the rewards flow: a user cannot enter the campaign (and therefore
/// cannot legitimately participate in rewards) outside the window, but
/// once registered their reward credit/claim is independent of the window.
///
/// This documents the boundary between the two contracts: the campaign
/// owns participation (and its window), while rewards owns balances.
#[test]
fn test_campaign_window_gates_rewards_flow() {
    let env = Env::default();

    let campaign_id = env.register_contract(None, CampaignContract);
    let campaign = CampaignContractClient::new(&env, &campaign_id);
    let rewards_id = env.register_contract(None, RewardsContract);
    let rewards = RewardsContractClient::new(&env, &rewards_id);

    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    campaign.initialize(&admin);
    rewards.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();

    // Window opens at t=1_000 and closes at t=2_000.
    campaign.set_window(&admin, &0, &1_000, &2_000);
    assert_eq!(campaign.get_window(), (1_000, 2_000));

    let dummy_leaf: BytesN<32> = BytesN::from_array(&env, &[0u8; 32]);
    let empty_proof: SdkVec<BytesN<32>> = SdkVec::new(&env);

    // Before the window, registration is rejected with the exact error
    // and no rewards credit can be tied to a real participant yet.
    env.ledger().with_mut(|li| li.timestamp = 500);
    assert!(!campaign.is_within_window());
    assert_eq!(
        campaign.try_register(&user, &dummy_leaf, &empty_proof, &None, &None),
        Err(Ok(CampaignError::OutsideTimeWindow))
    );
    assert!(!campaign.is_participant(&user));

    // Inside the window, registration succeeds and the rewards flow runs.
    env.ledger().with_mut(|li| li.timestamp = 1_500);
    assert!(campaign.is_within_window());
    assert!(campaign.register(&user, &dummy_leaf, &empty_proof, &None, &None));
    rewards.credit(&admin, &user, &200);
    rewards.claim(&user, &50);

    // After the window closes, the existing participant keeps their
    // rewards balance — the window gates *registration*, not balances.
    env.ledger().with_mut(|li| li.timestamp = 5_000);
    assert!(!campaign.is_within_window());
    assert!(campaign.is_participant(&user));
    assert_eq!(rewards.balance(&user), 150);
    assert_eq!(rewards.total_claimed(), 50);

    // A second user trying to register after the window closes is still
    // rejected, even though the campaign is otherwise active.
    let latecomer = Address::generate(&env);
    assert_eq!(
        campaign.try_register(&latecomer, &dummy_leaf, &empty_proof, &None, &None),
        Err(Ok(CampaignError::OutsideTimeWindow))
    );
    assert_eq!(campaign.get_participant_count(), 1);
}

#[test]
fn test_schema_version_and_migrate_entrypoint() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let other = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    assert_eq!(client.schema_version(), 1);

    env.mock_all_auths();
    let migrated = client.migrate(&admin, &1);
    assert_eq!(migrated, 1);
    assert_eq!(client.schema_version(), 1);

    let unsupported = client.try_migrate(&admin, &2);
    assert_eq!(unsupported, Err(Ok(Error::UnsupportedMigration)));

    let unauthorized = client.try_migrate(&other, &1);
    assert_eq!(unauthorized, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_campaign_multiplier_applies_to_credit() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_campaign_multiplier(&admin, &42u64, &12_500u32); // 1.25x
    let balance = client.credit_for_campaign(&admin, &user, &42u64, &100u64);
    assert_eq!(balance, 125);
    assert_eq!(client.balance(&user), 125);
}

#[test]
fn test_campaign_multiplier_rounding_floor() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();
    client.set_campaign_multiplier(&admin, &7u64, &9_999u32);
    let balance = client.credit_for_campaign(&admin, &user, &7u64, &3u64);
    assert_eq!(balance, 2);
}

#[test]
fn test_randomized_points_accounting_invariants() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let users = seed_users(&env, 3);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    env.mock_all_auths();

    let mut rng = 0xC0FFEE_u64;
    let mut credited_total = 0u64;
    let mut expected_balances = [0u64; 3];

    for _ in 0..100 {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let op = (rng % 3) as u8;
        let index = (rng as usize) % users.len();

        match op {
            0 => {
                let amount = (rng % 25) + 1;
                client.credit(&admin, &users[index], &amount);
                expected_balances[index] = expected_balances[index].saturating_add(amount);
                credited_total = credited_total.saturating_add(amount);
            }
            1 => {
                let balance = expected_balances[index];
                if balance > 0 {
                    let amount = (rng % balance) + 1;
                    client.claim(&users[index], &amount);
                    expected_balances[index] -= amount;
                }
            }
            _ => {
                let target = (index + 1) % users.len();
                let balance = expected_balances[index];
                if balance > 0 {
                    let amount = (rng % balance) + 1;
                    client.admin_transfer(&admin, &users[index], &users[target], &amount);
                    expected_balances[index] -= amount;
                    expected_balances[target] = expected_balances[target].saturating_add(amount);
                }
            }
        }

        let observed_balance_total: u64 = users.iter().map(|user| client.balance(user)).sum();
        let expected_balance_total: u64 = expected_balances.iter().copied().sum();

        assert_eq!(observed_balance_total, expected_balance_total);
        assert_eq!(
            observed_balance_total + client.total_claimed(),
            credited_total
        );
    }
}

#[test]
fn test_tiered_rewards_sorting_and_credit() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Tiers: [(10, 100), (0, 10), (20, 50)]
    // Sorted should be: [(10, 100), (20, 50), (0, 10)]
    let mut input_tiers = Vec::new(&env);
    input_tiers.push_back((10, 100));
    input_tiers.push_back((0, 10));
    input_tiers.push_back((20, 50));

    client.set_tiers(&admin, &1u64, &input_tiers);

    // Verify lookup for various ranks
    assert_eq!(client.get_tier_for_rank(&5, &1u64), 100);
    assert_eq!(client.get_tier_for_rank(&10, &1u64), 100);
    assert_eq!(client.get_tier_for_rank(&11, &1u64), 50);
    assert_eq!(client.get_tier_for_rank(&20, &1u64), 50);
    assert_eq!(client.get_tier_for_rank(&21, &1u64), 10);
    assert_eq!(client.get_tier_for_rank(&100, &1u64), 10);

    // Credit user by rank 5 (gets 100 points).
    // `env.events().all()` reflects events from the most recent invocation, so
    // we assert it right after `credit_by_rank` (before any further client
    // calls, including the `balance` view call). That single invocation emits
    // the inner `credit` event followed by the `tier_credit` event — the
    // earlier `set_tiers` event belongs to a prior, separate invocation.
    let balance = client.credit_by_rank(&admin, &user, &5u64, &1u64);
    assert_eq!(balance, 100);

    let tier_credit_event = Symbol::new(&env, "tier_credit");
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![
                    &env,
                    symbol_short!("credit").into_val(&env),
                    user.clone().into_val(&env)
                ],
                100u64.into_val(&env)
            ),
            (
                contract_id.clone(),
                vec![
                    &env,
                    tier_credit_event.into_val(&env),
                    user.clone().into_val(&env)
                ],
                (5u64, 100u64).into_val(&env)
            )
        ]
    );

    assert_eq!(client.balance(&user), 100);

    // Credit user by rank 25 (gets 10 points)
    let balance = client.credit_by_rank(&admin, &user, &25u64, &1u64);
    assert_eq!(balance, 110);
    assert_eq!(client.balance(&user), 110);

    // Clear tiers
    client.clear_tiers(&admin, &1u64);
    assert_eq!(client.get_tier_for_rank(&5, &1u64), 0);
}

// ── Rate Limiting Tests (issue #324) ─────────────────────────────────────────

#[test]
fn test_rate_limit_enforced() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Allow 2 calls per window of 10 ledgers.
    client.set_credit_rate_limit(&admin, &2u32, &10u32);
    assert_eq!(client.get_credit_rate_limit(), (2u32, 10u32));

    // First two calls succeed.
    client.credit(&admin, &user, &10);
    client.credit(&admin, &user, &10);
    assert_eq!(client.credit_call_count(&admin), 2);

    // Third call in the same window is rejected.
    let result = client.try_credit(&admin, &user, &10);
    assert_eq!(result, Err(Ok(Error::RateLimitExceeded)));
    assert_eq!(client.balance(&user), 20);
}

#[test]
fn test_rate_limit_window_rollover_resets_count() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Window of 10 ledgers, max 1 call per window.
    client.set_credit_rate_limit(&admin, &1u32, &10u32);

    // At ledger 5 (window 0): one call succeeds, second fails.
    env.ledger().with_mut(|li| li.sequence_number = 5);
    client.credit(&admin, &user, &10);
    assert_eq!(
        client.try_credit(&admin, &user, &10),
        Err(Ok(Error::RateLimitExceeded))
    );

    // At ledger 15 (window 1): count resets, one call succeeds again.
    env.ledger().with_mut(|li| li.sequence_number = 15);
    assert_eq!(client.credit_call_count(&admin), 0);
    client.credit(&admin, &user, &10);
    assert_eq!(client.credit_call_count(&admin), 1);
    assert_eq!(client.balance(&user), 20);
}

#[test]
fn test_rate_limit_batch_credit_counts_as_n_calls() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user_a = Address::generate(&env);
    let user_b = Address::generate(&env);
    let user_c = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Max 2 calls per window.
    client.set_credit_rate_limit(&admin, &2u32, &10u32);

    // Batch of 2 recipients uses up both slots.
    let recipients = vec![&env, (user_a.clone(), 10u64), (user_b.clone(), 10u64)];
    client.batch_credit(&admin, &recipients);
    assert_eq!(client.credit_call_count(&admin), 2);

    // A batch of 1 more should fail.
    let recipients2 = vec![&env, (user_c.clone(), 10u64)];
    let result = client.try_batch_credit(&admin, &recipients2);
    assert_eq!(result, Err(Ok(Error::RateLimitExceeded)));
}

#[test]
fn test_rate_limit_zero_disables_limiting() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // 0 means unlimited.
    client.set_credit_rate_limit(&admin, &0u32, &10u32);

    for _ in 0..20 {
        client.credit(&admin, &user, &1);
    }
    assert_eq!(client.balance(&user), 20);
}

// ── Snapshot Tests (issue #325) ───────────────────────────────────────────────

#[test]
fn test_snapshot_creation_and_retrieval() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    env.ledger().with_mut(|li| li.sequence_number = 42);
    client.snapshot(&admin, &1u64);

    assert_eq!(client.get_snapshot(&1u64), Some(42u64));
    assert_eq!(client.get_snapshot(&99u64), None);
}

#[test]
fn test_snapshot_list_snapshots() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    env.ledger().with_mut(|li| li.sequence_number = 10);
    client.snapshot(&admin, &1u64);
    env.ledger().with_mut(|li| li.sequence_number = 20);
    client.snapshot(&admin, &2u64);

    let list = client.list_snapshots();
    assert_eq!(list.len(), 2);
    assert_eq!(list.get(0).unwrap(), (1u64, 10u64));
    assert_eq!(list.get(1).unwrap(), (2u64, 20u64));
}

#[test]
fn test_snapshot_emits_event() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    env.ledger().with_mut(|li| li.sequence_number = 77);
    client.snapshot(&admin, &5u64);

    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![&env, SNAPSHOT_EVENT.into_val(&env), 5u64.into_val(&env)],
                77u64.into_val(&env)
            )
        ]
    );
}

#[test]
fn test_snapshot_empty_list() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    let list = client.list_snapshots();
    assert_eq!(list.len(), 0);
}

// ── Vesting Tests (issue #326) ────────────────────────────────────────────────

#[test]
fn test_vesting_claim_before_start_returns_zero() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Vesting starts at ledger 100, ends at 200.
    env.ledger().with_mut(|li| li.sequence_number = 50);
    let vest_id = client.credit_vested(&admin, &user, &1000u64, &100u32, &200u32);
    assert_eq!(vest_id, 0u64);

    // Before start, nothing is unlocked.
    assert_eq!(client.vested_balance(&user), 0);
    let result = client.try_claim_vested(&user, &vest_id, &1);
    assert_eq!(result, Err(Ok(Error::InsufficientBalance)));
}

#[test]
fn test_vesting_claim_at_halfway_unlocks_half() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Vesting: 1000 points, ledgers 0 → 100.
    client.credit_vested(&admin, &user, &1000u64, &0u32, &100u32);

    // At ledger 50, exactly 500 should be unlocked.
    env.ledger().with_mut(|li| li.sequence_number = 50);
    assert_eq!(client.vested_balance(&user), 500);
    assert_eq!(client.total_vested(&user), 1000);

    let remaining = client.claim_vested(&user, &0u64, &500u64);
    assert_eq!(remaining, 0);
    assert_eq!(client.vested_balance(&user), 0);
}

#[test]
fn test_vesting_claim_at_end_unlocks_all() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    client.credit_vested(&admin, &user, &500u64, &0u32, &100u32);

    env.ledger().with_mut(|li| li.sequence_number = 100);
    assert_eq!(client.vested_balance(&user), 500);

    let remaining = client.claim_vested(&user, &0u64, &500u64);
    assert_eq!(remaining, 0);
    assert_eq!(client.vested_balance(&user), 0);
}

#[test]
fn test_vesting_claim_more_than_unlocked_errors() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // 1000 points, vesting 0 → 100; at ledger 50, only 500 is unlocked.
    client.credit_vested(&admin, &user, &1000u64, &0u32, &100u32);
    env.ledger().with_mut(|li| li.sequence_number = 50);

    let result = client.try_claim_vested(&user, &0u64, &501u64);
    assert_eq!(result, Err(Ok(Error::InsufficientBalance)));
}

#[test]
fn test_vesting_not_found_errors() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    let result = client.try_claim_vested(&user, &99u64, &10u64);
    assert_eq!(result, Err(Ok(Error::VestingNotFound)));
}

#[test]
fn test_vesting_multiple_schedules() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Two vesting schedules.
    client.credit_vested(&admin, &user, &200u64, &0u32, &100u32);
    client.credit_vested(&admin, &user, &300u64, &0u32, &100u32);

    assert_eq!(client.total_vested(&user), 500);

    env.ledger().with_mut(|li| li.sequence_number = 100);
    // Both fully vested.
    assert_eq!(client.vested_balance(&user), 500);

    client.claim_vested(&user, &0u64, &200u64);
    client.claim_vested(&user, &1u64, &300u64);
    assert_eq!(client.vested_balance(&user), 0);
}

#[test]
fn test_vesting_emits_events() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    client.credit_vested(&admin, &user, &100u64, &0u32, &50u32);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![
                    &env,
                    VESTED_CREDIT_EVENT.into_val(&env),
                    user.clone().into_val(&env)
                ],
                (0u64, 100u64).into_val(&env)
            )
        ]
    );

    env.ledger().with_mut(|li| li.sequence_number = 50);
    client.claim_vested(&user, &0u64, &100u64);
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                contract_id.clone(),
                vec![
                    &env,
                    VESTED_CLAIM_EVENT.into_val(&env),
                    user.clone().into_val(&env)
                ],
                (0u64, 100u64).into_val(&env)
            )
        ]
    );
}

// ── 2-step admin transfer (issue #281) ───────────────────────────────────────

fn setup_admin_rotation() -> (Env, RewardsContractClient<'static>, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    (env, client, admin, new_admin)
}

#[test]
fn test_propose_and_accept_admin_happy_path() {
    let (env, client, admin, new_admin) = setup_admin_rotation();
    assert_eq!(Some(client.admin()), Some(admin.clone()));
    assert_eq!(client.pending_admin(), None);

    client.propose_admin(&admin, &new_admin);
    assert_eq!(client.pending_admin(), Some(new_admin.clone()));
    // Admin doesn't change until accepted.
    assert_eq!(Some(client.admin()), Some(admin.clone()));

    // Accept only succeeds after the 24-hour cooling period.
    env.ledger()
        .with_mut(|li| li.timestamp = ADMIN_ROTATION_COOLDOWN_SECS);
    client.accept_admin(&new_admin);
    assert_eq!(Some(client.admin()), Some(new_admin.clone()));
    assert_eq!(client.pending_admin(), None);
}

#[test]
fn test_accept_admin_before_cooldown_fails() {
    let (env, client, admin, new_admin) = setup_admin_rotation();
    client.propose_admin(&admin, &new_admin);

    // One second short of the cooling period.
    env.ledger()
        .with_mut(|li| li.timestamp = ADMIN_ROTATION_COOLDOWN_SECS - 1);
    let result = client.try_accept_admin(&new_admin);
    assert_eq!(result, Err(Ok(Error::AdminCooldownActive)));
    assert_eq!(client.admin(), admin);

    // Exactly at the cooling-period boundary the accept succeeds.
    env.ledger()
        .with_mut(|li| li.timestamp = ADMIN_ROTATION_COOLDOWN_SECS);
    client.accept_admin(&new_admin);
    assert_eq!(client.admin(), new_admin);
}

#[test]
fn test_propose_admin_without_accept_keeps_old_admin() {
    let (_env, client, admin, new_admin) = setup_admin_rotation();
    client.propose_admin(&admin, &new_admin);
    // pending_admin set but admin slot unchanged.
    assert_eq!(Some(client.admin()), Some(admin.clone()));
    assert_eq!(client.pending_admin(), Some(new_admin));
}

#[test]
fn test_non_admin_cannot_propose() {
    let (env, client, _admin, new_admin) = setup_admin_rotation();
    let imposter = Address::generate(&env);
    let result = client.try_propose_admin(&imposter, &new_admin);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_only_pending_can_accept() {
    let (env, client, admin, new_admin) = setup_admin_rotation();
    let third_party = Address::generate(&env);
    client.propose_admin(&admin, &new_admin);
    let result = client.try_accept_admin(&third_party);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
    // Admin slot still untouched.
    assert_eq!(Some(client.admin()), Some(admin.clone()));
}

#[test]
fn test_accept_without_proposal_fails() {
    let (_env, client, _admin, new_admin) = setup_admin_rotation();
    let result = client.try_accept_admin(&new_admin);
    assert_eq!(result, Err(Ok(Error::NoPendingAdmin)));
}

#[test]
fn test_cancel_admin_transfer_clears_pending() {
    let (_env, client, admin, new_admin) = setup_admin_rotation();
    client.propose_admin(&admin, &new_admin);
    client.cancel_admin_transfer(&admin);
    assert_eq!(client.pending_admin(), None);
    // Subsequent accept fails because nothing pending.
    let result = client.try_accept_admin(&new_admin);
    assert_eq!(result, Err(Ok(Error::NoPendingAdmin)));
}

#[test]
fn test_propose_overwrites_previous_proposal() {
    let (env, client, admin, new_admin) = setup_admin_rotation();
    let later_admin = Address::generate(&env);
    client.propose_admin(&admin, &new_admin);
    client.propose_admin(&admin, &later_admin);
    assert_eq!(client.pending_admin(), Some(later_admin.clone()));
    // Original proposed admin can no longer accept.
    env.ledger()
        .with_mut(|li| li.timestamp = ADMIN_ROTATION_COOLDOWN_SECS);
    let result = client.try_accept_admin(&new_admin);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
    // The later proposal still works.
    client.accept_admin(&later_admin);
    assert_eq!(Some(client.admin()), Some(later_admin.clone()));
}

// ── Referral rewards (issue #656 / #603) ─────────────────────────────────────

/// Register + initialize a rewards contract and return `(env, client, admin)`.
fn setup_rewards<'a>() -> (Env, RewardsContractClient<'a>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    client.set_max_credit_per_call(&admin, &0);
    (env, client, admin)
}

#[test]
fn test_referral_config_set_and_get() {
    let (env, client, admin) = setup_rewards();
    assert_eq!(client.referral_config(), (0, 0));

    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &5_000);
    assert_eq!(client.referral_config(), (1_000, 5_000));
}

#[test]
fn test_referral_config_rejects_invalid() {
    let (env, client, admin) = setup_rewards();
    env.mock_all_auths();
    assert_eq!(
        client.try_set_referral_config(&admin, &0, &0),
        Err(Ok(Error::InvalidReferralConfig))
    );
    assert_eq!(
        client.try_set_referral_config(&admin, &200_000, &0),
        Err(Ok(Error::InvalidReferralConfig))
    );
}

#[test]
fn test_referral_config_requires_admin() {
    let (env, client, admin) = setup_rewards();
    let other = Address::generate(&env);
    env.mock_all_auths();
    assert_eq!(
        client.try_set_referral_config(&other, &1_000, &0),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn test_pay_referral_bonus_credits_and_records() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);

    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0); // 10%, uncapped

    let bonus = client.pay_referral_bonus(&admin, &referrer, &referee, &1_000);
    assert_eq!(bonus, 100); // 1000 * 10% = 100

    assert_eq!(client.balance(&referrer), 100);
    assert_eq!(client.referral_bonus_total(&referrer), 100);
    assert_eq!(client.referral_reward_count(&referrer), 1);
    assert_eq!(client.rewarded_referrer_of(&referee), Some(referrer));
}

#[test]
fn test_pay_referral_bonus_emits_events() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0);

    client.pay_referral_bonus(&admin, &referrer, &referee, &1_000);

    // A single payout emits the standard `credit` event (so balance indexers
    // stay consistent) followed by the `ref_bonus` attribution edge.
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                client.address.clone(),
                vec![
                    &env,
                    CREDIT_EVENT.into_val(&env),
                    referrer.clone().into_val(&env),
                ],
                100u64.into_val(&env),
            ),
            (
                client.address.clone(),
                vec![
                    &env,
                    REF_BONUS_EVENT.into_val(&env),
                    referrer.into_val(&env),
                    referee.into_val(&env),
                ],
                (100u64, 1_000u64).into_val(&env),
            ),
        ]
    );
}

#[test]
fn test_pay_referral_bonus_requires_configuration() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);
    env.mock_all_auths();
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &referrer, &referee, &1_000),
        Err(Ok(Error::ReferralNotConfigured))
    );
}

#[test]
fn test_self_referral_blocked() {
    let (env, client, admin) = setup_rewards();
    let user = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0);
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &user, &user, &1_000),
        Err(Ok(Error::SelfReferral))
    );
}

#[test]
fn test_referral_already_rewarded_is_idempotent() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0);

    client.pay_referral_bonus(&admin, &referrer, &referee, &1_000);
    // Second payout for the same referee is rejected (sybil/replay gate).
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &referrer, &referee, &1_000),
        Err(Ok(Error::ReferralAlreadyRewarded))
    );
    // State unchanged after the rejected replay.
    assert_eq!(client.balance(&referrer), 100);
    assert_eq!(client.referral_reward_count(&referrer), 1);
}

#[test]
fn test_circular_referral_blocked() {
    let (env, client, admin) = setup_rewards();
    let a = Address::generate(&env);
    let b = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0);

    // A refers B (ok), then B tries to refer A (cycle → blocked).
    client.pay_referral_bonus(&admin, &a, &b, &1_000);
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &b, &a, &1_000),
        Err(Ok(Error::CircularReferral))
    );
}

#[test]
fn test_per_referrer_cap_enforced() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee_a = Address::generate(&env);
    let referee_b = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &150); // cap 150

    client.pay_referral_bonus(&admin, &referrer, &referee_a, &1_000); // +100 -> 100
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &referrer, &referee_b, &1_000), // +100 -> 200 > 150
        Err(Ok(Error::ReferralCapExceeded))
    );
    // Capped attempt left no trace.
    assert_eq!(client.referral_bonus_total(&referrer), 100);
    assert_eq!(client.referral_reward_count(&referrer), 1);
    assert_eq!(client.rewarded_referrer_of(&referee_b), None);
}

#[test]
fn test_zero_bonus_rejected() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1, &0); // 0.01%
                                                // 1 * 1 / 10_000 = 0 -> rejected.
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &referrer, &referee, &1),
        Err(Ok(Error::ZeroReferralBonus))
    );
}

#[test]
fn test_pay_referral_bonus_requires_admin() {
    let (env, client, admin) = setup_rewards();
    let other = Address::generate(&env);
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0);
    assert_eq!(
        client.try_pay_referral_bonus(&other, &referrer, &referee, &1_000),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn test_paused_blocks_referral_bonus() {
    let (env, client, admin) = setup_rewards();
    let referrer = Address::generate(&env);
    let referee = Address::generate(&env);
    env.mock_all_auths();
    client.set_referral_config(&admin, &1_000, &0);
    client.set_paused(&admin, &0, &true, &Vec::new(&env));
    assert_eq!(
        client.try_pay_referral_bonus(&admin, &referrer, &referee, &1_000),
        Err(Ok(Error::ContractPaused))
    );
}

// ── Issue #1020: zero-amount and self-transfer guards ─────────────────────────

// ── nonce pruning (#451) ───────────────────────────────────────────────────

#[test]
fn test_prune_used_nonces_empty_is_noop() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    assert_eq!(client.prune_used_nonces(&10), 0);
}

#[test]
fn test_prune_used_nonces_zero_max_is_noop() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("TEST"), &symbol_short!("TST"));

    assert_eq!(client.prune_used_nonces(&0), 0);
}

#[test]
fn test_credit_zero_amount_rejected() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user = Address::generate(&env);
    env.mock_all_auths();
    assert_eq!(
        client.try_credit(&creditor, &user, &0),
        Err(Ok(Error::ZeroAmount)),
        "credit with amount=0 must return ZeroAmount"
    );
}

#[test]
fn test_credit_unauthorized_caller_rejected() {
    let (env, client, admin) = setup_rewards();
    let mallory = Address::generate(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();

    assert_eq!(
        client.try_credit(&mallory, &user, &500_000),
        Err(Ok(Error::Unauthorized)),
        "roleless caller must not mint points via credit"
    );
    assert_eq!(client.balance(&user), 0);
    assert_eq!(client.total_supply(), 0);
    let _ = admin;
}

#[test]
fn test_batch_credit_unauthorized_caller_rejected() {
    let (env, client, admin) = setup_rewards();
    let mallory = Address::generate(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();

    let recipients = vec![&env, (user.clone(), 500_000u64)];
    assert_eq!(
        client.try_batch_credit(&mallory, &recipients),
        Err(Ok(Error::Unauthorized)),
        "roleless caller must not mint points via batch_credit"
    );
    assert_eq!(client.balance(&user), 0);
    let _ = admin;
}

#[test]
fn test_credit_vested_unauthorized_caller_rejected() {
    let (env, client, admin) = setup_rewards();
    let mallory = Address::generate(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();

    assert_eq!(
        client.try_credit_vested(&mallory, &user, &1_000, &0, &100),
        Err(Ok(Error::Unauthorized)),
        "roleless caller must not mint vested points"
    );
    let _ = admin;
}

#[test]
fn test_default_credit_cap_is_enforced() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    // Freshly initialized contract must not mint unlimited amounts per call.
    assert_eq!(
        client.try_credit(&admin, &user, &1_000_001),
        Err(Ok(Error::CreditLimitExceeded))
    );
    assert_eq!(client.credit(&admin, &user, &1_000_000), 1_000_000);
}

#[test]
fn test_co_admin_can_credit() {
    let (env, client, admin) = setup_rewards();
    let co_admin = Address::generate(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();

    let pubkey = BytesN::from_array(&env, &[7u8; 32]);
    client.add_co_admin(&admin, &co_admin, &pubkey);
    assert_eq!(client.credit(&co_admin, &user, &250), 250);
}

#[test]
fn test_claim_zero_amount_rejected() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user = Address::generate(&env);
    env.mock_all_auths();
    client.credit(&creditor, &user, &1_000);
    assert_eq!(
        client.try_claim(&user, &0),
        Err(Ok(Error::ZeroAmount)),
        "claim with amount=0 must return ZeroAmount"
    );
}

#[test]
fn test_admin_transfer_zero_amount_rejected() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let from = Address::generate(&env);
    let to = Address::generate(&env);
    env.mock_all_auths();
    client.credit(&creditor, &from, &500);
    assert_eq!(
        client.try_admin_transfer(&admin, &from, &to, &0),
        Err(Ok(Error::ZeroAmount)),
        "admin_transfer with amount=0 must return ZeroAmount"
    );
}

#[test]
fn test_admin_transfer_self_transfer_rejected() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user = Address::generate(&env);
    env.mock_all_auths();
    client.credit(&creditor, &user, &500);
    assert_eq!(
        client.try_admin_transfer(&admin, &user, &user, &100),
        Err(Ok(Error::SelfTransfer)),
        "admin_transfer with from==to must return SelfTransfer"
    );
}

#[test]
fn test_credit_vested_zero_amount_rejected() {
    let (env, client, admin) = setup_rewards();
    let from = Address::generate(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();
    env.ledger().set_sequence_number(100);
    assert_eq!(
        client.try_credit_vested(&from, &user, &0, &100, &200),
        Err(Ok(Error::ZeroAmount)),
        "credit_vested with total_amount=0 must return ZeroAmount"
    );
}

// ── Issue #1021: total_supply conservation ────────────────────────────────────

#[test]
fn test_total_supply_increments_on_credit() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user = Address::generate(&env);
    env.mock_all_auths();
    assert_eq!(client.total_supply(), 0);
    client.credit(&creditor, &user, &1_000);
    assert_eq!(client.total_supply(), 1_000);
    client.credit(&creditor, &user, &500);
    assert_eq!(client.total_supply(), 1_500);
}

#[test]
fn test_total_supply_decrements_on_claim() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let user = Address::generate(&env);
    env.mock_all_auths();
    client.credit(&creditor, &user, &2_000);
    assert_eq!(client.total_supply(), 2_000);
    client.claim(&user, &300);
    assert_eq!(
        client.total_supply(),
        1_700,
        "claim must reduce total_supply"
    );
}

#[test]
fn test_total_supply_conservation_across_multi_user_ops() {
    let (env, client, admin) = setup_rewards();
    let creditor = admin.clone();
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    env.mock_all_auths();

    client.credit(&creditor, &alice, &3_000);
    client.credit(&creditor, &bob, &1_000);
    assert_eq!(client.total_supply(), 4_000);

    client.claim(&alice, &500);
    client.claim(&bob, &200);
    assert_eq!(client.total_supply(), 3_300);

    // admin_transfer must NOT change total supply.
    // It is admin-gated — a random address is Unauthorized.
    client.admin_transfer(&admin, &alice, &bob, &100);
    assert_eq!(
        client.total_supply(),
        3_300,
        "admin_transfer must be supply-neutral"
    );

    // sum of individual balances must equal total_supply
    let alice_bal = client.balance(&alice);
    let bob_bal = client.balance(&bob);
    assert_eq!(
        alice_bal + bob_bal,
        client.total_supply(),
        "sum of balances must equal total_supply"
    );
}

#[test]
fn test_prune_used_nonces_removes_stale_entries() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    let co1 = Address::generate(&env);
    let key1 = gen_keypair(1);
    let pub1 = BytesN::from_array(&env, &key1.verifying_key().to_bytes());
    client.add_co_admin(&admin, &co1, &pub1);
    client.set_multisig_threshold(&admin, &1);

    let mut buf = [0u8; 1];
    buf[0] = true as u8;
    let args_hash: BytesN<32> = env.crypto().sha256(&Bytes::from_slice(&env, &buf)).into();

    let nonce = 7u64;
    let sig = sign_op(&env, &key1, OP_SET_PAUSED, nonce, &args_hash);
    client.set_paused(&admin, &nonce, &true, &vec![&env, (co1, sig)]);
    let (_, nonce_count, _) = client.storage_stats();
    assert_eq!(nonce_count, 1);

    // Not yet expired.
    assert_eq!(client.prune_used_nonces(&10), 0);

    env.ledger()
        .with_mut(|li| li.sequence_number += NONCE_TTL_LEDGERS + 1);
    let pruned = client.prune_used_nonces(&10);
    assert_eq!(pruned, 1);

    let (_, _, expired) = client.storage_stats();
    assert_eq!(expired, 0);
}

#[test]
fn test_prune_used_nonces_respects_max_entries_cap() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    let co1 = Address::generate(&env);
    let key1 = gen_keypair(1);
    let pub1 = BytesN::from_array(&env, &key1.verifying_key().to_bytes());
    client.add_co_admin(&admin, &co1, &pub1);
    client.set_multisig_threshold(&admin, &1);

    let mut buf = [0u8; 1];
    buf[0] = true as u8;
    let args_hash: BytesN<32> = env.crypto().sha256(&Bytes::from_slice(&env, &buf)).into();

    for nonce in 0..5u64 {
        let sig = sign_op(&env, &key1, OP_SET_PAUSED, nonce, &args_hash);
        client.set_paused(&admin, &nonce, &true, &vec![&env, (co1.clone(), sig)]);
    }
    let (_, nonce_count, _) = client.storage_stats();
    assert_eq!(nonce_count, 5);

    env.ledger()
        .with_mut(|li| li.sequence_number += NONCE_TTL_LEDGERS + 1);

    assert_eq!(client.prune_used_nonces(&2), 2);
    assert_eq!(client.prune_used_nonces(&2), 2);
    assert_eq!(client.prune_used_nonces(&2), 1);
    assert_eq!(client.prune_used_nonces(&2), 0);
}

// ── co-admin multisig for set_paused (#454) ─────────────────────────────────

#[test]
fn test_multisig_2_of_3_one_signature_fails() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    let co1 = Address::generate(&env);
    let co2 = Address::generate(&env);
    let co3 = Address::generate(&env);
    let key1 = gen_keypair(1);
    let key2 = gen_keypair(2);
    let key3 = gen_keypair(3);
    let pub1 = BytesN::from_array(&env, &key1.verifying_key().to_bytes());
    let pub2 = BytesN::from_array(&env, &key2.verifying_key().to_bytes());
    let pub3 = BytesN::from_array(&env, &key3.verifying_key().to_bytes());

    client.add_co_admin(&admin, &co1, &pub1);
    client.add_co_admin(&admin, &co2, &pub2);
    client.add_co_admin(&admin, &co3, &pub3);
    client.set_multisig_threshold(&admin, &2);
    assert_eq!(client.multisig_threshold(), 2);

    let mut buf = [0u8; 1];
    buf[0] = true as u8;
    let args_hash: BytesN<32> = env.crypto().sha256(&Bytes::from_slice(&env, &buf)).into();
    let nonce = 1u64;
    let sig1 = sign_op(&env, &key1, OP_SET_PAUSED, nonce, &args_hash);

    let result = client.try_set_paused(&admin, &nonce, &true, &vec![&env, (co1, sig1)]);
    assert_eq!(result, Err(Ok(Error::InsufficientSignatures)));
    assert!(!client.is_paused());
}

#[test]
fn test_multisig_2_of_3_two_signatures_succeed_and_nonce_replay_fails() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    let co1 = Address::generate(&env);
    let co2 = Address::generate(&env);
    let co3 = Address::generate(&env);
    let key1 = gen_keypair(1);
    let key2 = gen_keypair(2);
    let key3 = gen_keypair(3);
    let pub1 = BytesN::from_array(&env, &key1.verifying_key().to_bytes());
    let pub2 = BytesN::from_array(&env, &key2.verifying_key().to_bytes());
    let pub3 = BytesN::from_array(&env, &key3.verifying_key().to_bytes());

    client.add_co_admin(&admin, &co1, &pub1);
    client.add_co_admin(&admin, &co2, &pub2);
    client.add_co_admin(&admin, &co3, &pub3);
    client.set_multisig_threshold(&admin, &2);

    let mut buf = [0u8; 1];
    buf[0] = true as u8;
    let args_hash: BytesN<32> = env.crypto().sha256(&Bytes::from_slice(&env, &buf)).into();
    let nonce = 1u64;
    let sig1 = sign_op(&env, &key1, OP_SET_PAUSED, nonce, &args_hash);
    let sig2 = sign_op(&env, &key2, OP_SET_PAUSED, nonce, &args_hash);

    client.set_paused(
        &admin,
        &nonce,
        &true,
        &vec![&env, (co1.clone(), sig1), (co2.clone(), sig2)],
    );
    assert!(client.is_paused());

    // Replaying the same nonce fails even with valid signatures over different args.
    let mut buf2 = [0u8; 1];
    buf2[0] = false as u8;
    let args_hash2: BytesN<32> = env.crypto().sha256(&Bytes::from_slice(&env, &buf2)).into();
    let sig1b = sign_op(&env, &key1, OP_SET_PAUSED, nonce, &args_hash2);
    let sig2b = sign_op(&env, &key2, OP_SET_PAUSED, nonce, &args_hash2);
    let result = client.try_set_paused(
        &admin,
        &nonce,
        &false,
        &vec![&env, (co1, sig1b), (co2, sig2b)],
    );
    assert_eq!(result, Err(Ok(Error::NonceReused)));
    assert!(client.is_paused());
}

// ── SEP-41 allowance / approve / transfer_from / burn_from tests (#550) ──────

fn setup_sep41(env: &Env) -> (Address, RewardsContractClient<'_>, Address) {
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();
    client.enable_token_mode(
        &admin,
        &symbol_short!("Trivela"),
        &symbol_short!("TVL"),
        &7u32,
    );
    (admin, client, contract_id)
}

#[test]
fn test_sep41_approve_and_allowance() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);

    env.mock_all_auths();
    // Credit owner so they have a balance
    client.credit(&admin, &owner, &100);
    // Grant allowance, no expiry
    client.sep41_approve(&owner, &spender, &50, &0);
    assert_eq!(client.sep41_allowance(&owner, &spender), 50);
}

#[test]
fn test_sep41_transfer_from_consumes_allowance() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.mock_all_auths();
    client.credit(&admin, &owner, &100);
    client.sep41_approve(&owner, &spender, &40, &0);

    client.sep41_transfer_from(&spender, &owner, &recipient, &30);

    assert_eq!(client.sep41_balance(&owner), 70);
    assert_eq!(client.sep41_balance(&recipient), 30);
    // Remaining allowance
    assert_eq!(client.sep41_allowance(&owner, &spender), 10);
}

#[test]
fn test_sep41_over_spend_rejected() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);

    env.mock_all_auths();
    client.credit(&admin, &owner, &100);
    client.sep41_approve(&owner, &spender, &20, &0);

    // Attempt to spend 50 with only 20 allowed
    let result = client.try_sep41_transfer_from(&spender, &owner, &spender, &50);
    assert_eq!(result, Err(Ok(Error::AllowanceExceeded)));
}

#[test]
fn test_sep41_expired_approval_rejected() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);

    env.mock_all_auths();
    client.credit(&admin, &owner, &100);

    // Set approval expiring at ledger 10
    env.ledger().set_sequence_number(5);
    client.sep41_approve(&owner, &spender, &50, &10);
    assert_eq!(client.sep41_allowance(&owner, &spender), 50);

    // Advance past expiry
    env.ledger().set_sequence_number(11);
    let result = client.try_sep41_transfer_from(&spender, &owner, &spender, &10);
    assert_eq!(result, Err(Ok(Error::ApprovalExpired)));
}

#[test]
fn test_sep41_re_approve_resets_amount_and_expiry() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);

    env.mock_all_auths();
    client.credit(&admin, &owner, &100);
    env.ledger().set_sequence_number(5);

    client.sep41_approve(&owner, &spender, &20, &10);
    assert_eq!(client.sep41_allowance(&owner, &spender), 20);

    // Re-approve with higher amount and later expiry
    client.sep41_approve(&owner, &spender, &80, &20);
    assert_eq!(client.sep41_allowance(&owner, &spender), 80);

    // Still within new expiry
    env.ledger().set_sequence_number(15);
    client.sep41_transfer_from(&spender, &owner, &spender, &80);
    assert_eq!(client.sep41_balance(&owner), 20);
}

#[test]
fn test_sep41_zero_amount_approve_clears_allowance() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);

    env.mock_all_auths();
    client.credit(&admin, &owner, &100);
    client.sep41_approve(&owner, &spender, &50, &0);
    assert_eq!(client.sep41_allowance(&owner, &spender), 50);

    // Re-approve with zero effectively revokes
    client.sep41_approve(&owner, &spender, &0, &0);
    assert_eq!(client.sep41_allowance(&owner, &spender), 0);
}

#[test]
fn test_sep41_burn_from_uses_allowance() {
    let env = Env::default();
    let (admin, client, _) = setup_sep41(&env);
    let owner = Address::generate(&env);
    let spender = Address::generate(&env);

    env.mock_all_auths();
    client.credit(&admin, &owner, &100);
    client.sep41_approve(&owner, &spender, &30, &0);

    client.sep41_burn_from(&spender, &owner, &20);

    assert_eq!(client.sep41_balance(&owner), 80);
    assert_eq!(client.sep41_allowance(&owner, &spender), 10);
}

#[test]
fn test_sep41_token_mode_disabled_rejects_approve() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let spender = Address::generate(&env);

    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // token_mode is not enabled — all SEP-41 ops should fail
    let result = client.try_sep41_approve(&admin, &spender, &100, &0);
    assert_eq!(result, Err(Ok(Error::TokenModeNotEnabled)));
}

// ── Timelocked clawback (#729) ────────────────────────────────────────────────

fn setup_clawback() -> (Env, Address, RewardsContractClient<'static>) {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();
    (env, admin, client)
}

#[test]
fn test_propose_clawback_returns_id() {
    let (env, admin, client) = setup_clawback();
    let user = Address::generate(&env);
    client.credit(&admin, &user, &500);

    let id = client.propose_clawback(&admin, &user, &100);
    assert_eq!(id, 0);

    // Second proposal gets the next id.
    let id2 = client.propose_clawback(&admin, &user, &50);
    assert_eq!(id2, 1);
}

#[test]
fn test_propose_clawback_rejected_when_overbudget() {
    let (env, admin, client) = setup_clawback();
    let user = Address::generate(&env);
    client.credit(&admin, &user, &100);

    let result = client.try_propose_clawback(&admin, &user, &200);
    assert_eq!(result, Err(Ok(Error::ClawbackOverspend)));
}

#[test]
fn test_execute_clawback_rejected_before_timelock() {
    let (env, admin, client) = setup_clawback();
    let user = Address::generate(&env);
    client.credit(&admin, &user, &500);

    let id = client.propose_clawback(&admin, &user, &100);

    // Advance ledger, but not past the full timelock.
    env.ledger().with_mut(|li| {
        li.sequence_number += CLAWBACK_TIMELOCK_LEDGERS / 2;
    });

    let result = client.try_execute_clawback(&admin, &id);
    assert_eq!(result, Err(Ok(Error::ClawbackTimelocked)));
}

#[test]
fn test_execute_clawback_succeeds_after_timelock() {
    let (env, admin, client) = setup_clawback();
    let user = Address::generate(&env);
    client.credit(&admin, &user, &500);

    let id = client.propose_clawback(&admin, &user, &200);

    env.ledger().with_mut(|li| {
        li.sequence_number += CLAWBACK_TIMELOCK_LEDGERS;
    });

    client.execute_clawback(&admin, &id);
    assert_eq!(client.balance(&user), 300);
    assert_eq!(client.total_supply(), 300);
}

#[test]
fn test_cancel_clawback_prevents_execution() {
    let (env, admin, client) = setup_clawback();
    let user = Address::generate(&env);
    client.credit(&admin, &user, &500);

    let id = client.propose_clawback(&admin, &user, &100);
    client.cancel_clawback(&admin, &id);

    env.ledger().with_mut(|li| {
        li.sequence_number += CLAWBACK_TIMELOCK_LEDGERS;
    });

    let result = client.try_execute_clawback(&admin, &id);
    assert_eq!(result, Err(Ok(Error::ClawbackNotFound)));
    // Balance unchanged.
    assert_eq!(client.balance(&user), 500);
}

#[test]
fn test_execute_clawback_replay_rejected() {
    let (env, admin, client) = setup_clawback();
    let user = Address::generate(&env);
    client.credit(&admin, &user, &500);

    let id = client.propose_clawback(&admin, &user, &100);

    env.ledger().with_mut(|li| {
        li.sequence_number += CLAWBACK_TIMELOCK_LEDGERS;
    });

    client.execute_clawback(&admin, &id);

    let replay = client.try_execute_clawback(&admin, &id);
    assert_eq!(replay, Err(Ok(Error::ClawbackNotFound)));
}

// ── Redemption reserve reconciliation (issue #834) ───────────────────────────

fn setup_redemption(env: &Env) -> (RewardsContractClient<'_>, Address, Address, Address) {
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));

    let sac = env.register_stellar_asset_contract_v2(admin.clone());
    let asset = sac.address();
    soroban_sdk::token::StellarAssetClient::new(env, &asset).mint(&admin, &1_000_000);

    (client, admin, asset, contract_id)
}

#[test]
fn test_redeem_conserves_reserve() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, asset, _) = setup_redemption(&env);
    let user = Address::generate(&env);

    // 100 bps = 0.01 asset per point.
    client.set_redemption_rate(&admin, &0, &asset, &100);
    client.fund_reserve(&admin, &10_000);
    client.credit(&admin, &user, &5_000);

    let reserve_before = client.redemption_reserve();
    let paid = client.redeem(&user, &1_000);
    // 1000 points * 100 bps / 10000 = 10 asset units.
    assert_eq!(paid, 10);

    let reserve_after = client.redemption_reserve();
    // Invariant: the redemption's payout equals the reserve delta exactly.
    assert_eq!(reserve_before as i128 - reserve_after as i128, paid);
    // Invariant: the mirrored counter matches the real SAC balance held by
    // the contract, since nothing else has touched the token balance.
    let token_client = soroban_sdk::token::Client::new(&env, &asset);
    assert_eq!(
        token_client.balance(&client.address) as u64,
        reserve_after
    );
}

#[test]
fn test_redeem_rejects_when_desynced_above_actual_balance() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, asset, contract_id) = setup_redemption(&env);
    let user = Address::generate(&env);

    client.set_redemption_rate(&admin, &0, &asset, &10_000); // 1:1
    client.fund_reserve(&admin, &100);
    client.credit(&admin, &user, &1_000);

    // Simulate the exact desync issue #834 describes: the mirrored counter
    // says more is available than the SAC token balance actually holds (an
    // external transfer out, a bad reconciliation, etc.), without touching
    // the real token balance.
    env.as_contract(&contract_id, || {
        env.storage().instance().set(&REDEMPTION_RESERVE, &10_000u64);
    });
    assert_eq!(client.redemption_reserve(), 10_000);

    // The real SAC balance is still only 100, so redeeming 500 points
    // (worth 500 asset units at 1:1) must be rejected even though the
    // mirrored counter claims to have 10,000 available.
    let result = client.try_redeem(&user, &500);
    assert_eq!(result, Err(Ok(Error::InsufficientReserve)));

    // A redemption within the *actual* balance still succeeds.
    let paid = client.redeem(&user, &100);
    assert_eq!(paid, 100);
}

// ── Emergency timelock (issue #838) ──────────────────────────────────────────

fn setup_timelock(env: &Env) -> (RewardsContractClient<'_>, Address) {
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();
    (client, admin)
}

#[test]
fn test_timelock_defaults_and_configurable_delay() {
    let env = Env::default();
    let (client, admin) = setup_timelock(&env);

    assert_eq!(client.timelock_delay(), DEFAULT_TIMELOCK_DELAY);
    client.set_timelock_delay(&admin, &0, &500);
    assert_eq!(client.timelock_delay(), 500);
}

#[test]
fn test_timelock_early_execute_rejected() {
    let env = Env::default();
    let (client, admin) = setup_timelock(&env);
    client.set_timelock_delay(&admin, &0, &1_000);

    let op_hash = BytesN::from_array(&env, &[7u8; 32]);
    let eta = client.queue_timelock(&admin, &op_hash);
    assert_eq!(eta, 1_000);

    let result = client.try_execute_timelock(&admin, &op_hash);
    assert_eq!(result, Err(Ok(Error::TimeLockActive)));
}

#[test]
fn test_timelock_queue_then_execute() {
    let env = Env::default();
    let (client, admin) = setup_timelock(&env);
    client.set_timelock_delay(&admin, &0, &100);

    let op_hash = BytesN::from_array(&env, &[9u8; 32]);
    let eta = client.queue_timelock(&admin, &op_hash);

    env.ledger().with_mut(|li| {
        li.sequence_number = eta;
    });

    client.execute_timelock(&admin, &op_hash);
    assert_eq!(client.timelock_eta(&op_hash), None);

    // Executed entries cannot be replayed.
    let replay = client.try_execute_timelock(&admin, &op_hash);
    assert_eq!(replay, Err(Ok(Error::TimelockNotFound)));
}

#[test]
fn test_timelock_cancel() {
    let env = Env::default();
    let (client, admin) = setup_timelock(&env);

    let op_hash = BytesN::from_array(&env, &[3u8; 32]);
    client.queue_timelock(&admin, &op_hash);
    assert!(client.timelock_eta(&op_hash).is_some());

    client.cancel_timelock(&admin, &op_hash);
    assert_eq!(client.timelock_eta(&op_hash), None);

    let result = client.try_cancel_timelock(&admin, &op_hash);
    assert_eq!(result, Err(Ok(Error::TimelockNotFound)));
}

#[test]
fn test_timelock_double_queue_rejected() {
    let env = Env::default();
    let (client, admin) = setup_timelock(&env);

    let op_hash = BytesN::from_array(&env, &[1u8; 32]);
    client.queue_timelock(&admin, &op_hash);

    let result = client.try_queue_timelock(&admin, &op_hash);
    assert_eq!(result, Err(Ok(Error::TimelockAlreadyQueued)));
}

#[test]
fn test_multi_token_reward_pool_add_and_supported_assets() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    client.initialize(&admin);

    let usdc = Address::generate(&env);
    let xlm = Address::generate(&env);

    client.add_reward_asset(&usdc);
    client.add_reward_asset(&xlm);

    let assets = client.get_supported_assets();
    assert_eq!(assets.len(), 2);
    assert_eq!(assets.get(0).unwrap(), usdc);
    assert_eq!(assets.get(1).unwrap(), xlm);

    let alice = Address::generate(&env);
    client.credit_rewards(&alice, &usdc, &500);
    assert_eq!(client.get_reward_pool_balance(&usdc), 500);
    assert_eq!(client.get_participant_reward_balance(&alice, &usdc), 500);
    assert_eq!(client.get_reward_pool_balance(&xlm), 0);
}

// ── issue #1470: emergency pause mechanism ───────────────────────────────────

#[test]
fn test_pause_unpause_round_trip() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Contract starts unpaused; credit and claim succeed.
    client.credit(&admin, &user, &50);
    assert_eq!(client.balance(&user), 50);

    // Pause — all state-mutating paths return ContractPaused.
    client.set_paused(&admin, &0, &true, &Vec::new(&env));
    assert!(client.is_paused());
    assert_eq!(
        client.try_credit(&admin, &user, &10),
        Err(Ok(Error::ContractPaused))
    );
    assert_eq!(
        client.try_claim(&user, &1),
        Err(Ok(Error::ContractPaused))
    );

    // Unpause — operations resume; balance is unchanged from the paused period.
    client.set_paused(&admin, &1, &false, &Vec::new(&env));
    assert!(!client.is_paused());
    client.credit(&admin, &user, &10);
    assert_eq!(client.balance(&user), 60);
}

#[test]
fn test_per_class_pause_credit_independent_of_claim() {
    let env = Env::default();
    let contract_id = env.register_contract(None, RewardsContract);
    let client = RewardsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    client.initialize(&admin, &symbol_short!("Trivela"), &symbol_short!("TVL"));
    env.mock_all_auths();

    // Pre-fund balance so claim has something to draw from.
    client.credit(&admin, &user, &100);

    // Pause the credit class only.
    client.set_paused_credit(&admin, &true);

    // Credit is blocked; claim is still allowed.
    assert_eq!(
        client.try_credit(&admin, &user, &10),
        Err(Ok(Error::ContractPaused))
    );
    client.claim(&user, &5);
    assert_eq!(client.balance(&user), 95);

    // Unpause credit; both paths work again.
    client.set_paused_credit(&admin, &false);
    client.credit(&admin, &user, &20);
    assert_eq!(client.balance(&user), 115);
}
