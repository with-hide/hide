# Antigravity CLI 1.5.19 conversation in a plain folder

A real transcript agy 1.5.19 wrote on 2026-11-29 in a folder that is no Git repository, in a throwaway home with no account history.
agy had been told to trust the folder before the conversation started, so its index row named the folder (`workspace_uris` `["file:///<folder>"]`); the test writes that row for its own temporary folder.
Its two steps are the typed prompt and the model's `ask_question` call with the choices `a.txt` and `b.txt`.
The same prompt given as `agy -i` in a folder agy did not trust yet ran behind agy's trust question and left `workspace_uris` empty, which the test writes too.
