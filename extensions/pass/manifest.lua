return {
    name = "pass",
    title = "Passwords",
    description = "Copy passwords, fields and one-time codes from the pass password store",
    version = "1.0.0",
    api_version = 1,

    commands = {
        { name = "search", title = "Search Passwords", description = "Find an entry of ~/.password-store and copy its password, a field or its OTP code", icon = "key-round", mode = "view" },
    },
    -- process.execute: runs `pass` (and only `pass`). It must be unconfined: gpg needs the gpg-agent
    -- socket and the pinentry window of the desktop session, which the sandbox hides.
    -- filesystem.read: lists the store to find the entries (it never reads the .gpg files itself).
    -- clipboard.write: copies the secret, marked sensitive so clipboard managers skip it.
    permissions = { "process.execute", "filesystem.read", "clipboard.write" },
    grants = { exec = { "pass" }, exec_unconfined = { "pass" }, fs_read = { "~/.password-store" } },
}
