// Whether a message box offers talk mode (docs/ui-behavior/voice-input.md, Talk mode). Off for now: the operator hid it
// until its speed is good enough (2026-12-20), and dictation stays. With it off no box shows the waveform, the dictation
// chord pressed twice stays one dictation, 🎤's hint says nothing of talk, and the phone's box shows no talk button; the
// talk code stays for the day it comes back, its unit tests turning this on through a mock.

/** Talk mode is offered in the boxes that can talk. */
export const TALK_OFFERED: boolean = false;
