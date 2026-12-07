# The owner's vision, as one prompt

Compiled 2026-12-07 from every direction the owner gave between 2026-12-02 and 2026-12-05. Part 1 is a prompt that can be handed to any agent or person. Part 2 is the owner's own words, unedited. Part 3 says where each part is written up in this repository.

---

## Part 1: the prompt

You are building **compuse**: an open-source computer-use agent written in Rust. It is meant to beat the commercial agents (Muesli's Windows agent, Alma, Mimi and others) and to be the best value for money of any system of its kind. Targets are Windows and macOS.

### What we are really building

A computer-use agent that can do anything a person can do with a keyboard and mouse is **the foundation, not the product**. Others will build that too. The product is **a second brain with really good computer use**:

- **It watches closely**, with consent, and works out what is going on without being told.
- **It remembers** what the user was asked and what they promised, even when they forget.
- **It reminds at the right moment** and offers to do the work: "want me to put an agent on that?"
- **It acts** through real computer use in any app, and through tools exposed by MCP servers.
- **It learns routines.** Over time it studies how the user works, so recurring work becomes nearly one click. Eventually it runs models custom-trained on the user's own work.

**The yardstick example.** The owner edits videos on a website. In a chat, someone sends a video with details ("cut it to 60 seconds, add captions, by Friday"). The agent must notice that the request was made and remember it even if the owner forgets. Before the deadline, with nothing done yet, it reminds them, and it offers to put an agent on it. It closes the item when it sees the finished video sent back. After a few of these it knows the routine. The screen observer is good enough when this works without the owner saying anything.

**The first user.** A developer running 15–20 agent sessions at once (Claude Code, Codex, terminals, browsers, CI, pull request reviews) across different products. Today the human is the scheduler. compuse keeps track of all of it and says what needs them now.

### How capable it must be

- **Deep tasks, not just "open YouTube".** One example seen online: from a "top 5 edits" clip, find which movie a scene comes from, go to the streaming provider the user is already signed into, find the movie, and jump to that scene. compuse must handle tasks of that depth.
- **Benchmark goal: 80–90% on OSWorld-class benchmarks with a cheap model.** The best systems reach about 90% with frontier models. Matching that cheaply is the whole bet.
  - Open models (for example DeepSeek) should be viable; a frontier model should not be required for every step.
  - Use every lever: smaller observations, prompt compression (study the small-model prompt reducers and consider training our own), memory of verified routines, a cheap model with escalation to a frontier model only when a local check fails.
- **It must feel instant.** Hill-climb latency, bytes sent, and lag. Track every metric and drive each one as low as possible. Core infrastructure may be redesigned when the numbers prove it is faster overall.
- **Take what is good from open source**, legally (MIT, Apache, BSD and similar only), including ideas from the Muesli Windows agent the owner liked.

### How to think

- Always look for **innovative solutions**, never just the conventional one. Think beyond what is normal ("make the product 100× better").
- **Research before doing anything**, from primary sources, and cite them.
- **Think before every step, trivial or important.**
- Work out the **hardest realistic task** and make sure it can be done end to end.
- Audit the market: where we stand against every similar product, and how we beat them.

### Rules for the codebase

- **No comments in source code.** A ratchet lint enforces it; non-obvious decisions become ADRs.
- **Measure before and after** every change on the hot path. A regression needs a written reason.
- **Safety is fixed.**
  - Validate model output locally.
  - Confirm destructive, external, financial and credential actions.
  - Never read or type into password fields.
  - Never write private content to diagnostics.
  - "Done" requires observed evidence.

### Working mode

- **Build all the software first; testing on real machines comes later.** The owner will run the paid model evaluations themselves on their laptop.
- **Keep building down the roadmap** and push each verified increment.

### The roadmap that came out of this

- **Foundation, built.**
  - Engine, planners, and backends: Windows (UIA), macOS (AX), browser (CDP), Linux (AT-SPI).
  - Muscle memory, element selection, frontier escalation, and the evaluation suite.
- **The companion, built.**
  - Session switchboard, screen observer, requests and commitments, reminders, and delegation to agents.
  - MCP tools, scripted-day evaluations, and contracts between assistants.
  - An outbox that writes nudges where the user already looks.
- **Next.**
  - Compile the interface into typed functions.
  - A shadow desktop for safe attempts.
  - Negative latency: pre-drafting the next request.
  - The user as the training set: personal models.
  - A shared map of every app.

---

## Part 2: the owner's own words

> Alma inc, I think the computer use I have built for windows in muesli is really good, we should be able to beat them as an open source alternative

> Go through all the open source computer use agent stuff and take anything which is good. … Do you think continuing in this language is the best way to go, or do we shift to something more better like Rust … We are not only aiming for Windows, we are also going to aim for Mac OS … I liked the Windows computer use because, like, if I said, go to YouTube and find this video for me, it was able to do that … a person was watching a top 5 edits from a movie scene, and he was able to use the computer use agent to go into the specific provider which provides that movie, and it already had logged in … find that movie, find that scene where this is from, and go there, which was crazy.

> Also add rules to agents.md to always research before doing anything and not to write comments.
> [comment audit: tautology, excuse, stale, decision record; lint ban with a ratchet; /delete-comment skill]
> Hillclimb the latency, bytes transferred, and overall lag of my app. Make it lightning fast. Track all metrics and get each of them as low as possible. Feel free to redesign core infrastructure if it makes the app faster overall.

> The muesli computer use is just an example of something I like the implementation for. We are gonna take stuff from it.

> yeah go with rust, start porting

> Maybe add a rule to think more in every trivial or important steps

> All these different things come up with very innovative solutions always

> Why can't we make our system so that even open source models like DeepSeek v4.1 or is opus 5.5 needed for such high level computer use

> I want our system to be the most capable. Have you seen that product mimi something [projectminimi.com]

> I want our computer use to be most capable and think of ways where the capabilities can be more useful to an actual user. If we build a capable computer use agent which can basically do anything a human can do on a computer, that is not the main point. … Some kind of thing where it's always watching you … for a developer … an assistant sort of agent … It can remember things the developer is doing. He may be running 15-20 sessions at the same time of different products he's building, so this can keep track of all that. … Studying a person's routine, and then we can even custom train models to be better at things the human does using computer use. … First step is building the computer use agent which can basically do anything a human can do on a computer, with a keyboard and mouse. Then we will need to come up with scenarios and ideas and what we can build on top of it.

> Testing cannot be done right now. So first we need to build everything we can software wise, and then we'll do testing after few days.

> Add commitments to the vision and research it

> The screen observer should be so good … our product is a second brain with really good computer use … It's gonna be able to do stuff through MCP servers. … I edit videos on this site. … Somebody will be sending me a video to edit with the details, and it should be smart enough to remember the fact that it was sent to me, and I should do it even if I forget it. The agent should be able to remind me and offer that let's put an agent on that. … Inferring context by just closely watching, and over time it develops routines based on that.

> Do an audit of where do we stand with these type of things available in the market. Where are we and can we beat them? That's our plan ultimately.

> Best agent framework built on a model scores 90% … we should be able to do that with a cheap model … between 80 and 90 on a very cheap model. That's our goal. That way we can be the most bang for buck system ever. Think of innovative ways how we can achieve that. … Do the hill climbing … make everything as easy as possible … check out that caveman prompt reducer … a small model behind that … we can maybe build our own system for that, or borrow that model … We can even train our own model.

> Tell me what is the most complex task you can come up with and work out how it will work

> Think the most innovative way to make our product a 100x better. Exercise abstract thinking without commentary, think beyond the confines of what is normal.

> Add these to our roadmap and build them

> Build them all.

---

## Part 3: where each part lives in the repository

| Topic | Document |
| --- | --- |
| Vision and layers | `docs/product/vision.md`, `context/PRODUCT.md` |
| Thirty scenarios and the build order | `docs/product/scenarios.md` |
| Rules | `AGENTS.md`, ADRs 0002–0005, 0008 and 0012 |
| Market audit | `docs/research/market-audit.md` |
| Goal: 80–90% with a cheap model | ADR 0031, `docs/research/cheap-model-frontier.md` |
| Hardest task | `docs/product/hardest-task.md`, ADR 0038 |
| Twelve ideas for 100× | `docs/product/roadmap-100x.md`, ADR 0032 |
| Current state and next steps | `context/CURRENT.md`, `context/NEXT.md` |
