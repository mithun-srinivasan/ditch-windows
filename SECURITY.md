# Security

ditch-windows handles personal files and Wi-Fi passwords, so security reports are taken seriously.

Please report problems privately through [GitHub security advisories](https://github.com/mithun-srinivasan/ditch-windows/security/advisories/new), not in a public issue. Include what an attacker could do and how to reproduce it.

Only the latest release gets fixes.

## What it protects against

- Someone who gets your backup drive or storage account cannot read it without the passphrase.
- Damaged or altered backup records are detected before anything is restored.

## What it does not protect against

- Other people using the same Linux PC while Wi-Fi networks are restored. `nmcli` takes passwords as arguments, which are visible for a moment.
- Malware running as you, which can read what you can read.
- A weak or lost passphrase.
- Recovery of overwritten temporary files from an SSD by someone with physical access. Use BitLocker.
