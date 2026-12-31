# Security Policy

Project documentation: [Documentation index](docs/README.md) · [Architecture](docs/EN/Architecture.md) · [Status](docs/EN/Status.md)

## Supported Versions

Security fixes target the latest commit on `main` and the latest published release, if any.

## Reporting a Vulnerability

Do not open a public issue for security vulnerabilities.

Use GitHub private vulnerability reporting: open the repository **Security** tab and select **Report a vulnerability**. This creates a private security advisory visible only to maintainers. No email address is published for security reports.

Please include:

- affected version or commit;
- operating system and Docker version;
- reproduction steps or proof of concept;
- expected and actual behavior;
- potential impact;
- redacted logs or configuration.

Never include real credentials, tokens, private keys, or personal data in the report.

## What to Expect

Reports are reviewed on a best-effort basis. We will acknowledge the report, ask for clarification if needed, work on a fix, and coordinate public disclosure after a fix is available. There is no bug bounty program.

## Scope

In scope:

- the `sbxn` host CLI;
- container isolation and mounts;
- read-only enforcement for connected knowledge-base mounts;
- credential, token, and secret leakage in logs, state, or generated files;
- command injection, path traversal, and symlink handling in generated files and deployment scripts;
- per-project state isolation.

Out of scope:

- vulnerabilities solely in third-party tools such as Docker, mise, or agent CLIs that are not caused by `sbxn`;
- intentional command execution by an agent inside the sandbox;
- configurations that explicitly expose the Docker socket or disable isolation;
- social engineering and infrastructure attacks.

## Safe Harbor

Good-faith security research is welcome. Do not access other users' data, disrupt services, or use destructive testing against systems you do not own. Test against local sandboxes and redact all sensitive data in reports.

## Disclosure

Please allow time for a fix before public disclosure. We will coordinate disclosure with the reporter through the private advisory.
