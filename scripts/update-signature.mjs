// The signature of a release's update files (`latest-mac.yml`, `latest.yml`,
// `latest-linux.yml`), one owner for both ends: the private publisher signs
// and the asset gate checks through this file, and the app's updater
// (`desktop/src/main/signedFeed.ts`) checks through the same functions.
//
// `<update file>.sig` is one line, the base64 of an Ed25519 signature
// (RFC 8032) over the update file's own name and its exact bytes. The bytes
// name the version and every installer's sha512, so the signature covers what
// is installed; the name keeps one signed file from standing in for another.
import { createPrivateKey, createPublicKey, sign, verify } from "node:crypto";

/**
 * The public keys an update may be signed with, as base64 SPKI: the one in
 * use, then the spare whose private key is never in GitHub. An app keeps the
 * two it was built with, so replacing one here reaches only later versions.
 * The publisher signs with the first alone.
 */
export const UPDATE_PUBLIC_KEYS = Object.freeze([
  // The operator's two keys go here in place of this comment; until then the app installs nothing and the gate refuses every release.
]);

const SIGNATURE = /^[A-Za-z0-9+/]{86}==\n?$/;

export function signatureName(updateInfo) {
  return `${updateInfo}.sig`;
}

function publicKey(spki) {
  const key = createPublicKey({ key: Buffer.from(spki, "base64"), format: "der", type: "spki" });
  if (key.asymmetricKeyType !== "ed25519") throw new Error(`an update key must be Ed25519, not ${key.asymmetricKeyType}`);
  return key;
}

function message(name, bytes) {
  return Buffer.concat([Buffer.from(`hide-update-signature-v1\n${name}\n`), bytes]);
}

/** Refuses a key list a release cannot ship: anything but two different Ed25519 public keys. */
export function requireUpdateKeys(keys) {
  if (!Array.isArray(keys) || keys.length !== 2) throw new Error("a release needs two update public keys, the one in use and the spare (UPDATE_PUBLIC_KEYS in scripts/update-signature.mjs)");
  if (publicKey(keys[0]).equals(publicKey(keys[1]))) throw new Error("the spare update key must differ from the one in use");
}

/** The text of `<name>.sig` for the update file `name` holding `bytes`; `privateKey` is PKCS#8 PEM. */
export function signUpdateInfo(name, bytes, privateKey) {
  const key = createPrivateKey(privateKey);
  if (key.asymmetricKeyType !== "ed25519") throw new Error(`the update signing key must be Ed25519, not ${key.asymmetricKeyType}`);
  return `${sign(null, message(name, bytes), key).toString("base64")}\n`;
}

/** Throws unless `signature` is that of one of `keys` over the update file `name` holding exactly `bytes`. */
export function requireSignedUpdateInfo(name, bytes, signature, keys) {
  if (!SIGNATURE.test(signature)) throw new Error(`${signatureName(name)} is not an update signature`);
  const made = Buffer.from(signature, "base64");
  if (!keys.some((key) => verify(null, message(name, bytes), publicKey(key), made))) {
    throw new Error(`${name} is not signed with one of Hide's update keys`);
  }
}
