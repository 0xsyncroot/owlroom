# Community registry trust model

The community registry lets Owlroom discover and install third-party themes, plugins, and language grammars from [`utensils/claudette-community`](https://github.com/utensils/claudette-community). Because installed extensions run inside Owlroom — Lua plugins read your pull requests, grammars set how your code is highlighted — the bytes Owlroom downloads have to be authenticated before they hit your disk.

This page describes the trust chain that protects that path.

> [!NOTE]
> **Who runs the registry**
>
> The registry belongs to the Claudette project (Utensils). They review contributions and hold the signing key. Owlroom uses their registry as it is: it has no registry of its own, cannot sign entries, and does not review them.

## The trust anchor: an embedded minisign public key

Owlroom ships with a [minisign](https://jedisct1.github.io/minisign/) public key compiled directly into its binary. The matching secret key is held by the registry's maintainers. According to them, it is only in the GitHub Actions secrets of the `claudette-community` repository.

The current key fingerprint is:

```
982022ABB1139C7B
```

The same public key bytes are also published in plaintext at [`keys/community-registry.pub`](https://github.com/utensils/claudette-community/blob/main/keys/community-registry.pub) for transparency, so you can compare what's in `claudette-community` against what's embedded in your Owlroom build. The authoritative copy is the embedded one — the file in `claudette-community` is informational.

## What gets verified, and when

Every time you open the Community section of Settings or click Install, Owlroom:

1. Fetches `registry.json` and `registry.json.sig` in parallel from `raw.githubusercontent.com/utensils/claudette-community/main/`.
2. Verifies that `registry.json.sig` is a valid minisign signature over `registry.json` produced by the embedded public key.
3. Only then parses `registry.json`.
4. When you click Install, downloads the contribution tarball from `codeload.github.com/utensils/claudette-community/tar.gz/<commit-sha>` — pinned to the commit SHA the verified registry attests to, never to a mutable branch ref.
5. Recomputes the per-contribution content `sha256` from the unpacked bytes and compares against the value in the verified registry.

If any step fails — missing signature, signature signed by a key Owlroom doesn't trust, content hash mismatch — the install is refused with a user-visible error and nothing is written to disk.

## What this protects against

| Attack | Mitigation |
|---|---|
| Maintainer's GitHub account compromised; attacker pushes a malicious `registry.json` | Attacker doesn't have the signing key — the new file fails sig verification, no install |
| Network MITM (misconfigured CA, hostile WiFi, etc.) swaps registry bytes | Same — sig won't verify against the embedded key |
| Attacker rewrites the codeload tarball at `<commit-sha>` after publication | GitHub commit SHAs are immutable; rewriting them requires breaking SHA-1, and the secondary `sha256` content hash gates the install regardless |
| Replay of an older signed registry to suppress a security update | Mitigated partially — the older registry still pins each contribution to its `sha256`; a signed revocation list would close this, but does not exist yet |
| Tampering with `registry.json.sig` on the network | Sig fails to decode or fails to verify; install refused |

## What this does NOT protect against (yet)

- **Compromise of the CI signing key itself.** If the GitHub Actions secret leaks, an attacker can sign whatever they want. The fix is a new key, see below.
- **Malicious contributions submitted normally.** The signature only attests that *this is what the registry's maintainers reviewed* — not that what they reviewed is safe. PR review of new contributions is the human-in-the-loop gate.
- **`revocations.json` is not yet signed.**

## Key rotation

Only the registry's maintainers can change the signing key. Owlroom accepts a signature from any key that is built into the app. Today that is one key.

If the maintainers switch to a new key, Owlroom refuses the registry until a [new version of the app](../getting-started/installation.md#update) has the new public key. Extensions you already installed keep working.

## Verifying a published registry yourself

If you want to confirm a published registry hasn't been tampered with, install [minisign](https://jedisct1.github.io/minisign/) and run:

```sh
curl -sLO https://raw.githubusercontent.com/utensils/claudette-community/main/registry.json
curl -sLO https://raw.githubusercontent.com/utensils/claudette-community/main/registry.json.sig
curl -sLO https://raw.githubusercontent.com/utensils/claudette-community/main/keys/community-registry.pub
minisign -V -p community-registry.pub -m registry.json -x registry.json.sig
```

Expected output:

```
Signature and comment signature verified
Trusted comment: claudette-community registry signed at <ISO-8601> for source.sha=<git-sha>
```

The trusted comment binds the signature to a specific commit SHA. You can confirm that SHA exists on `main`:

```sh
git ls-remote https://github.com/utensils/claudette-community.git main
```

## See also

- [`utensils/claudette-community/keys/README.md`](https://github.com/utensils/claudette-community/blob/main/keys/README.md) — the published pubkey + maintainer-side rotation procedure
- [Privacy](../privacy.md#network-activity) — the addresses the app contacts
