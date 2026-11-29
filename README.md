# SwarmAI Rust examples

Keep this directory beside `swarm-ai-rust`. Each binary consumes the framework via a Cargo path dependency.

Start an Ollama server and set `OLLAMA_MODEL` to an installed model. Tool calling requires a model with tool support. Set `OLLAMA_BASE_URL` to use a server other than the default at `http://localhost:11434`.

| Example | Run from this directory |
| --- | --- |
| Researcher hands notes to an editor, then saves the article in `output/agent-handoff/` | `cargo run --bin agent-to-agent-task-handoff -- "Rust in embedded devices"` |
| Print model output as each text delta arrives | `cargo run --bin streaming-real-time-responses -- "Explain dependency ordering"` |
| Invoke a Rust word-count tool and return its result to the model | `cargo run --bin agent-with-tool-calling -- "One two three"` |
| Score, revise and edit an article using conditional graph edges | `cargo run --bin evaluator-optimizer-feedback-loop -- "sustainable energy"` |
| Generate four Mermaid diagrams and run the sequential graph locally | `cargo run --bin workflow-visualization-mermaid` |
| Load agents, tasks and dependencies from YAML | `cargo run --bin yaml-workflow-definition -- "agent frameworks"` |
| Recover from a transient tool denial, a model budget limit, or a request timeout | `cargo run --bin error-handling-and-recovery` |
| Coordinate four market specialists and write a Markdown report | `cargo run --bin competitive-market-analysis -- "cloud infrastructure providers"` |
| Collect, index and recall findings across three agents sharing memory | `cargo run --bin conversation-memory-persistence -- "sustainable energy technologies"` |
| Extract an invoice, nested customer address and order lines into Rust structs | `cargo run --bin typed-structured-output` |
| Create and complete a live task checklist through model tool calls | `cargo run --bin task-list -- "Plan a release"` |
| Wait for external canary metrics and resume the model with the payload | `cargo run --bin wait-for-signal` |
| Inspect calculator and time calls in a typed transcript | `cargo run --bin typed-message-history` |
| Route a support ticket to a specialist and escalate after quality review | `cargo run --bin customer-support-routing -- "My login stopped working"` |
| Compare English, Spanish and French regional analyses in an English synthesis | `cargo run --bin multi-language-translation -- "climate policy"` |
| Stream three rounds of debate and score the full transcript | `cargo run --bin multi-agent-debate -- "Libraries should lend tools"` |
| Guide a three-turn task plan with queued reminders | `cargo run --bin system-reminders` |
| Discover tools by keyword in a 15-entry catalog | `cargo run --bin tool-search` |
| Discover, load and invoke tools across conversation turns | `cargo run --bin deferred-tool-loading` |
| Gather deployment decisions with option and freeform questions | `cargo run --bin ask-user-question` |
| Develop an analysis over multiple turns and save its Markdown report | `cargo run --bin multi-turn-deep-reasoning -- "software engineering"` |
| Run background research while the foreground agent works | `cargo run --bin background-tasks` |
| Profile CSV, TSV, JSON or XML records and write business and outlier reports (defaults to sample data) | `cargo run --bin data-processing-pipeline -- data.csv` |
| Simulate editorial approval with scored reviews, checkpoints and revisions | `cargo run --bin human-approval-gate -- "Enterprise AI"` |
| Route slash commands and ordinary chat | `cargo run --bin slash-commands` (or append `-- "/help"` for offline help) |
| Write, score and review an article | `cargo run --bin unit-testing-agents-with-mocks -- "cloud architecture"` |
| Test the evaluation workflow with an in-process mock model | `cargo test --bin unit-testing-agents-with-mocks` |
| Compare Ollama and Anthropic on the same prompt (requires `ANTHROPIC_API_KEY`, optional `ANTHROPIC_MODEL`) | `cargo run --bin llm-client-spi` |
| Check numeric claims against a cited synthetic filing (Anthropic) | `cargo run --bin citation-required-pipeline` |
| Submit five filings, poll the batch and check summaries by request ID (Anthropic) | `cargo run --bin anthropic-batch` |
| Upload, list, verify, and delete a synthetic report (Anthropic Files API) | `cargo run --bin anthropic-files` |
| Generate and verify a signed evidence pack offline | `cargo run --bin evidence-pack-attestation` |
| Exercise error classification, loop detection, circuit breaking, and tool grouping offline | `cargo run --bin reliability-substrate` |
| Check prompt redaction, settings precedence and tool risk tiers offline | `cargo run --bin governance-substrate` |
| Train and restore two approval buckets in a seeded offline simulation | `cargo run --bin bandit-learning` |
| Learn from simulated policy approvals across runs | `cargo run --bin self-improving-plan-loop` |
| Audit a simulated deployment and ask the replanner for recovery steps | `cargo run --bin evolving-plan-loop` |
| Run a one-agent calculator quickstart | `cargo run --bin quickstart-template` |
| Share topic, audience, tone and length across a three-agent decision brief | `cargo run --bin shared-context-between-agents -- "event sourcing"` |
| Refine an investment memo against a seven-part rubric | `cargo run --bin iterative-investment-memo-refinement -- exhibits.txt 3` |

The iterative memo accepts a UTF-8 evidence file and a maximum pass count. Running it without arguments uses a fictional case. This version reads exhibits locally. The Java example also fetches filings and market data.

The competitive analysis researcher can use Google Custom Search when both
`GOOGLE_API_KEY` and `GOOGLE_SEARCH_ENGINE_ID` are configured. The tool reports
missing credentials to the agent so the report can identify its evidence gaps.
The manager writes the final synthesis to `output/competitive_analysis_report.md`.

Run the YAML loader with a composite workflow to pass a brief through parallel
research, hierarchical synthesis, and iterative review.

```sh
cargo run --bin yaml-workflow-definition -- "agent frameworks" yaml-workflow-definition/composite.yaml
```

Set `SWARM_SESSION_DB` to a SQLite file when running
`conversation-memory-persistence` to archive each agent's prompt and answer.
The agents can use the `session_search` tool to recall ranked excerpts across runs.

Set `SWARM_REDIS_URL` to a Redis connection URL to persist the conversation
example's shared agent memory across runs. It uses the Java backend's
`swarmai:memory:global` and per-agent sorted sets.

For local relational agent memory, set `SWARM_MEMORY_DB` to a SQLite file.
The example creates the table on the first run and recalls earlier findings
on later runs. If both memory backends are configured, `SWARM_REDIS_URL` takes
precedence. `SWARM_SESSION_DB` independently controls transcript archiving.

For PostgreSQL, set `SWARM_POSTGRES_URL` to a local socket configuration such
as `host=/var/run/postgresql dbname=swarm`. This uses the Java
`swarmai_memory` table, including its JSONB metadata. The example selects
Redis first, then PostgreSQL, then SQLite. Applications using TLS can pass
an established PostgreSQL client to `PostgresMemory::with_client`.

To release the process while the canary is pending, run
`cargo run --bin wait-for-signal -- --pause waits.sqlite`. Copy the printed wait
ID and resume in a new process with
`cargo run --bin wait-for-signal -- --resume waits.sqlite WAIT_ID "p99=42ms, healthy"`.
The stored transcript includes the original system prompt, tool calls, and replies.

The multilingual example streams five agents in sequence and writes the synthesis
and the outlier review under `output/`. Use `--language Italian "climate policy"`
to run its two-agent YAML workflow and write `output/multilanguage_report.md`.

Run the YAML debate graph with
`cargo run --bin yaml-workflow-definition -- "Libraries should lend tools" multi-agent-debate/workflow.yaml`.
The opponent increments the round counter after each exchange. The judge reads
the accumulated debate log after three rounds. The support routing graph is
available through the same command with a ticket and
`customer-support-routing/workflow.yaml`. Each node's `writes` mapping sends
its `$output` or a literal value to the named state channel.

The data-processing pipeline accepts JSON arrays of objects, a single object, or an object containing one record array. For XML, use a root containing rows of the same element type. Child elements become columns, and row attributes use an `@` prefix. Missing fields are counted as empty cells.
