# Rewards Contract

The Trivela rewards contract tracks user balances and claimed totals on Soroban.

## Events

- `credit` Topics: `(credit, user)` Data: credited `amount` as `u64`
- `claim` Topics: `(claim, user)` Data: claimed `amount` as `u64`

These events are emitted by the `credit` and `claim` contract functions so indexers and off-chain
services can track reward balance changes.

## Minimum claim amount

To prevent spam via many tiny claim transactions (each one costs a fee on mainnet), the admin can
set a minimum amount that a single `claim()` call must move:

- `set_min_claim(admin, min_amount)` — admin only. `0` disables the minimum (the default).
- `min_claim()` — returns the currently configured minimum (`0` if unset).
- `claim(user, amount)` returns `Error::BelowMinClaim` if `amount < min_claim` while a nonzero
  minimum is configured. A claim exactly equal to the minimum succeeds.
- Emits a `min_claim_set` event (data: the new minimum) whenever the admin changes it.

## Emergency pause runbook

The rewards contract supports a global pause flag and four independent per-class pause flags
(credit, claim, redeem, stake). All state-mutating operations return `Error::ContractPaused`
while the global flag is set; per-class flags add a finer-grained layer on top.

### Pausing

```bash
# Global pause — halts every state-mutating operation immediately.
# If a co-admin multisig threshold is configured, collect the required
# co-admin signatures first (see set_multisig_threshold / add_co_admin).
soroban contract invoke \
  --id <CONTRACT_ID> \
  --source <ADMIN_KEY> \
  -- set_paused \
  --admin <ADMIN_ADDRESS> \
  --nonce <CURRENT_NONCE> \
  --paused true \
  --signatures '[]'

# Credit-class only (does not affect claim, redeem, stake).
soroban contract invoke \
  --id <CONTRACT_ID> \
  --source <ADMIN_KEY> \
  -- set_paused_credit \
  --admin <ADMIN_ADDRESS> \
  --paused true
```

The on-chain `nonce` can be read with `soroban contract invoke ... -- admin_nonce`.
Increment it by 1 for each `set_paused` call.

### Verifying

```bash
soroban contract invoke --id <CONTRACT_ID> -- is_paused
```

Returns `true` while the global pause is active.

### Unpausing

Replace `--paused true` with `--paused false` in the commands above. All queued transactions
that were blocked will retry normally once the flag clears — no migration or redeployment needed.

### Per-class flags

| Function              | Affected operations                                       |
|-----------------------|-----------------------------------------------------------|
| `set_paused_credit`   | `credit`, `batch_credit`, `credit_vested`, `credit_by_rank` |
| `set_paused_claim`    | `claim`, `claim_vested`                                   |
| `set_paused_redeem`   | `redeem` and redeem-adjacent paths                        |
| `set_paused_stake`    | staking entry points                                      |

The global pause takes precedence: when it is active, per-class flags have no additional effect.
