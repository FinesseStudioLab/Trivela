// Tests for #1752 — POST /claims stellar_address validation.
// Run with: node --test src/routes/claims.test.js

import assert from 'node:assert/strict';
import test from 'node:test';
import request from 'supertest';
import express from 'express';
import { createClaimsRoutes } from './claims.js';

const VALID_G_ADDRESS = 'GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN';
const VALID_C_ADDRESS = 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4';

function buildApp(contractClient) {
  const app = express();
  app.use(express.json());
  app.use('/claims', createClaimsRoutes({ contractClient, logger: { info: () => {}, warn: () => {}, error: () => {} } }));
  return app;
}

test('POST /claims: accepts a valid G... account address', async () => {
  const app = buildApp({ claim: async () => ({ status: 'ok' }) });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: VALID_G_ADDRESS, campaign_id: 'camp-1' });
  assert.equal(res.status, 200);
  assert.equal(res.body.ok, true);
});

test('POST /claims: accepts a valid C... contract address', async () => {
  const app = buildApp({ claim: async () => ({ status: 'ok' }) });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: VALID_C_ADDRESS, campaign_id: 'camp-1' });
  assert.equal(res.status, 200);
});

test('POST /claims: rejects an arbitrary string with 400', async () => {
  const app = buildApp({ claim: async () => ({}) });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: 'not-a-stellar-address', campaign_id: 'camp-1' });
  assert.equal(res.status, 400);
  assert.equal(res.body.code, 'INVALID_STELLAR_ADDRESS');
});

test('POST /claims: rejects an empty string with 400', async () => {
  const app = buildApp({ claim: async () => ({}) });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: '', campaign_id: 'camp-1' });
  assert.equal(res.status, 400);
  assert.equal(res.body.code, 'INVALID_STELLAR_ADDRESS');
});

test('POST /claims: rejects a missing stellar_address with 400', async () => {
  const app = buildApp({ claim: async () => ({}) });
  const res = await request(app)
    .post('/claims')
    .send({ campaign_id: 'camp-1' });
  assert.equal(res.status, 400);
  assert.equal(res.body.code, 'INVALID_STELLAR_ADDRESS');
});

test('POST /claims: rejects a missing campaign_id with 400', async () => {
  const app = buildApp({ claim: async () => ({}) });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: VALID_G_ADDRESS });
  assert.equal(res.status, 400);
  assert.equal(res.body.code, 'VALIDATION_ERROR');
});

test('POST /claims: returns 503 when no contractClient is configured', async () => {
  const app = buildApp(undefined);
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: VALID_G_ADDRESS, campaign_id: 'camp-1' });
  assert.equal(res.status, 503);
  assert.equal(res.body.code, 'NOT_CONFIGURED');
});

test('POST /claims: returns 502 when contract invocation throws', async () => {
  const app = buildApp({ claim: async () => { throw new Error('RPC timeout'); } });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: VALID_G_ADDRESS, campaign_id: 'camp-1' });
  assert.equal(res.status, 502);
  assert.equal(res.body.code, 'CONTRACT_ERROR');
  assert.equal(res.body.detail, 'RPC timeout');
});

test('POST /claims: rejects a G... address that is too short', async () => {
  const app = buildApp({ claim: async () => ({}) });
  const res = await request(app)
    .post('/claims')
    .send({ stellar_address: 'GAAZI4TCR3TY5', campaign_id: 'camp-1' });
  assert.equal(res.status, 400);
  assert.equal(res.body.code, 'INVALID_STELLAR_ADDRESS');
});
