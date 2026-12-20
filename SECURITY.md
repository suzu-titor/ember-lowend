# Security and privacy

Use GitHub private vulnerability reporting if enabled, otherwise request a private contact from the owner without posting exploit details or traces. Include the affected commit and a minimal synthetic reproduction.

Treat imported files as untrusted. Use a private local staging directory on a hard-link capable filesystem. Avoid shared or redirected directories. Never select an executable supplied by a profile. A trusted binary can still write its own logs and preferences. Use a disposable account or isolated installation for testing. Never elevate Ember or disable protections. Inspect all output before sharing. Structured labels reduce accidental exposure but cannot guarantee anonymity.
