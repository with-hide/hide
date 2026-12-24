#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { compile } from 'json-schema-to-typescript';

// The generator emits only what the root union reaches, and the root is the
// frames that cross the socket. A snapshot section the contract declares is a
// $def no frame references, so each one the web reads is named here and
// emitted beside the root, with the $defs it refers to.
const SNAPSHOT_DEFS = ['usageSnapshot', 'usagePreferences', 'usagePinSetPayload', 'usageHiddenSetPayload', 'uiStateUsageHints', 'focusCheckoutPayload', 'interfaceLanguageSetPayload', 'agentLogoMode', 'agentLogoModeSetPayload', 'paneTurnRowMode', 'paneTurnRowModeSetPayload', 'colorThemeSetPayload', 'linkOpen', 'linkOpenSetPayload', 'htmlForm', 'viewShowAsPayload', 'terminalFrame', 'agentNotice', 'desktopNoticesPayload', 'desktopActivityPayload', 'humanTurnDonePayload', 'automationCall', 'automationResult', 'accessCall', 'accessResult', 'accessSnapshot', 'deskThreadOpener', 'deskThreadHeadFlags', 'deskThreadPlace', 'deskThreadStart', 'deskThreadOrigin', 'deskBotConversation', 'windowThread', 'accessIdPayload', 'botStarter', 'guestPaneClosePayload', 'deskTypingPayload', 'threadSource', 'deskMentionThread', 'deskThreadsRead', 'deskThreadsPage', 'deskOutsidePlace', 'voiceStart', 'voiceSession', 'voiceAudioHeader', 'voiceModel', 'voicePhrase', 'voiceUtteranceEnd', 'voiceFinal', 'voiceError'];

const root = path.resolve(import.meta.dirname, '../..');
const read = (contract) => JSON.parse(fs.readFileSync(path.join(root, 'contracts', contract), 'utf8'));
const options = { ignoreMinAndMaxItems: true };

/** `schema` with the fields that stand beside an `allOf` as one more of its halves: the compiler writes the `allOf` alone and drops them, as a union case's `kind`. */
export function wholeAllOf(schema) {
  if (Array.isArray(schema)) return schema.map(wholeAllOf);
  if (schema === null || typeof schema !== 'object') return schema;
  const { type, properties, required, allOf, ...rest } = Object.fromEntries(Object.entries(schema).map(([key, value]) => [key, wholeAllOf(value)]));
  const own = { ...(type && { type }), ...(properties && { properties }), ...(required && { required }) };
  return allOf && properties ? { ...rest, allOf: [...allOf, own] } : { ...rest, ...own, ...(allOf && { allOf }) };
}

/** The screen's types that are generated, by their file in `src/generated`. */
export async function generated() {
  const schema = read('hided-ws.schema.json');
  // One compiler pass owns shared definitions: usage is reached by both a
  // server frame and the standalone section exports, so separate passes would
  // declare its types twice. The wrapper is a type-generation root, not wire.
  const frames = await compile({
    type: 'object',
    properties: {
      frame: { title: 'HidedWs', oneOf: schema.oneOf },
      sections: { title: 'SnapshotSections', anyOf: SNAPSHOT_DEFS.map((name) => ({ $ref: `#/$defs/${name}` })) },
    },
    $defs: schema.$defs,
  }, 'HideWireTypes', { ...options, bannerComment: '/* Generated from contracts/hided-ws.schema.json. */' });

  // The core writes this contract from its own types, and an object of it
  // holds the fields it names and no other.
  const types = wholeAllOf(read('snapshot-types.schema.json'));
  const snapshot = await compile({
    type: 'object',
    properties: Object.fromEntries(Object.keys(types.$defs).map((name) => [name, { $ref: `#/$defs/${name}` }])),
    $defs: types.$defs,
  }, 'SnapshotTypes', { ...options, additionalProperties: false, bannerComment: '/* Generated from contracts/snapshot-types.schema.json. */' });
  return { 'hided-ws.ts': frames, 'snapshot.ts': snapshot };
}

if (process.argv[1] === import.meta.filename) {
  const out = path.join(root, 'web/src/generated');
  fs.mkdirSync(out, { recursive: true });
  for (const [name, text] of Object.entries(await generated())) {
    fs.writeFileSync(path.join(out, name), text);
    console.log(`wrote src/generated/${name}`);
  }
}
