# Translator connections

The Translator page selects a single service and model for the whole app.
Self Host uses the models managed by RPGMrt. Local checks for AI services
already running on this computer. External lets you save OpenAI-compatible
services on your network or on the internet.

**Local** checks the six standard ports on `127.0.0.1` in parallel. The
response identifies Ollama (11434), LM Studio (1234), llama.cpp (8080),
KoboldCpp (5001), vLLM (8000) or Jan (1337) when the server identifies itself.
A generic OpenAI model list identifies an OpenAI-compatible service.
Use **Check again** to refresh. **Use ▾** lists the available models.
The first translation with a model probes its capabilities.

**Scan network** starts only when pressed. It checks the same ports on the
private IPv4 /24s of this computer's active interfaces. The scan has at
most 32 probes in flight and a 350 ms deadline per address and port. Cancel
stops scheduling new probes. Each result can prefill a new connection. Local
and network discovery bypass proxies and ignore redirects.

**Add connection** takes a name, address, API key if required, and optional
model and price. **Test and save** sends a short synthetic completion. RPGMrt
stores the key through Secret Service on Linux or Credential Manager on
Windows. If the keychain is unavailable, RPGMrt shows a message and keeps
the key in memory for that process. Re-enter the key to use the connection
again after the app exits. Choose **Use** to switch to a saved connection.

### A loopback endpoint on a custom port

For an authenticated endpoint forwarded to your own computer, open
**Translator → External → Add connection**. Enter the loopback address with
its port, enter the API key, and use **List models** to confirm the intended
alias. Pick that exact alias, then choose **Test and save**. The active
translator is shown as **Local** because its address is loopback. The Local
discovery table checks only standard ports, so a forwarded service on a custom
port will not appear there. Saved credentials use the OS keychain described
above. For a headless test, `rpgmrt models --pair Japanese:English test connection`
uses the active saved connection and reads its key from the keychain.

A model list can include aliases for models that are not currently running.
Select the intended alias explicitly if the service loads models on demand.
When a service returns HTTP 401 or 403 during capability discovery, the test
reports that the service rejected the API key. Check the key and address
before trying again.
The first test may spend time measuring the endpoint's thinking and JSON
capabilities. On a server that verifies `reasoning_effort: "none"`, the app can
also send its configured reasoning level. The API log reports reasoning
tokens separately, and the app reads the translation from the visible
response. Long reasoning can use much of the request timeout before that
response arrives.

Translation Activity records retries and line validation problems. The run
summary reports the observed concurrency, token usage, and failed or partial
lines. When you share a service, set the parallel request limit for your share
of its available slots.

A loopback forward can carry game text to another computer. RPGMrt classifies
the connection by its configured address and cannot identify the far end of
a tunnel, so the off-computer indicator does not warn about this route.

The Flash-Next trial used the Linux Secret Service keychain from a headless
session. The saved connection passed the 34-line test. The measured replays
set the request deadlines.

Loopback, private and link-local IP addresses carry the **your network**
tag. Hostnames other than localhost carry the **internet** tag. The status
bar and game page show when the selected connection will send text off this
computer. The address is the boundary for the selected endpoint, so redirect
responses are handled as HTTP statuses instead of opening another address.

Before an internet translation, the game page estimates input and output
tokens for lines without usable cached translations. The estimate counts
roughly four UTF-8 bytes per token, with allowances for the system prompt
and JSON framing. If the connection has a price, the estimate also shows
USD. Context, model tokenization, reasoning tokens and retries can change the
bill. RPGMrt has no price database.

A 429 response pauses the job with **Waiting for rate limit** in progress
and Activity. RPGMrt uses the service's `Retry-After` when present and
backs off otherwise. It stops retrying if the requested wait exceeds 60
seconds or the request timeout. A service refusal shows **the service
refused this line** and leaves the line eligible for a later Translate.
