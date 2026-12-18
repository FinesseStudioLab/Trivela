// #1752 — /api/claims: validate stellar_address before passing to contract client.
//
// Without this guard any string reached the Soroban RPC, which returned a
// confusing simulation-level error instead of a clear 400.  Both account
// addresses (G... / Ed25519 public keys) and contract addresses (C...) are
// accepted; anything else is rejected immediately at the API layer.

import { Router } from 'express';
import { StrKey } from '@stellar/stellar-sdk';

/** Regex for Stellar contract IDs (C...). */
const CONTRACT_ID_RE = /^C[A-Z2-7]{55}$/;

/**
 * Return true when `address` is a valid Stellar account address (G...) or
 * contract address (C...).
 *
 * @param {unknown} address
 * @returns {boolean}
 */
function isValidStellarAddress(address) {
  if (typeof address !== 'string' || !address) return false;
  try {
    return StrKey.isValidEd25519PublicKey(address) || CONTRACT_ID_RE.test(address);
  } catch {
    return false;
  }
}

/**
 * @param {{
 *   contractClient?: { claim: (address: string, campaignId: string) => Promise<unknown> };
 *   logger?: { info: Function; warn: Function; error: Function };
 * }} options
 */
export function createClaimsRoutes({ contractClient, logger = console } = {}) {
  const router = Router();

  // POST /claims
  //   Body: { stellar_address: string, campaign_id: string }
  //   Returns: 200 { ok: true, result } on success, 400 on invalid input.
  router.post('/', async (req, res) => {
    const { stellar_address, campaign_id } = req.body ?? {};

    // Issue #1752: validate stellar_address format at the API layer so the
    // contract client never receives an arbitrary string.
    if (!isValidStellarAddress(stellar_address)) {
      return res.status(400).json({
        error:
          'stellar_address must be a valid Stellar account address (G...) or contract address (C...)',
        code: 'INVALID_STELLAR_ADDRESS',
      });
    }

    if (!campaign_id || typeof campaign_id !== 'string' || !campaign_id.trim()) {
      return res.status(400).json({
        error: 'campaign_id is required',
        code: 'VALIDATION_ERROR',
      });
    }

    if (!contractClient) {
      logger.warn?.('claims: contractClient not configured');
      return res.status(503).json({
        error: 'Claims contract not configured',
        code: 'NOT_CONFIGURED',
      });
    }

    try {
      const result = await contractClient.claim(stellar_address, campaign_id.trim());
      logger.info?.(`claims: success address=${stellar_address} campaign=${campaign_id}`);
      return res.status(200).json({ ok: true, result });
    } catch (err) {
      logger.error?.({ err }, 'claims: contract invocation failed');
      return res.status(502).json({
        error: 'Contract invocation failed',
        code: 'CONTRACT_ERROR',
        detail: err?.message,
      });
    }
  });

  return router;
}
