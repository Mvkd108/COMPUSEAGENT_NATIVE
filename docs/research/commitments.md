# Commitments: never miss what you promised

## Question

How can commitments be detected reliably, locally, and without nagging, then tracked until they are done? Commitments here are promises the user makes, requests made of the user, and action items from meetings and agent sessions, found in text the user writes or sees.

## Why now

The owner pointed at minimi (https://www.projectminimi.com/, read 2026-12-03). Its landing page is a placeholder that reads only: "an ai agent that is a mini version of you. It remembers your context across your commitments - tasks, follow-ups, and meetings". It says nothing about method, platforms or privacy. We take the framing, commitments as a first-class object, and nothing else.

## Sources (each opened and read)

- **[Cohen04]** W. W. Cohen, V. R. Carvalho, T. M. Mitchell. *Learning to Classify Email into "Speech Acts"*. EMNLP 2004, pp. 309–316. https://aclanthology.org/W04-3240/ (PDF read).
  - Defines the email verbs Request, Propose, Amend, Commit, Deliver (and Refuse).
    - "A commit message commits the sender to some future course of action, or confirms the senders' intent to comply".
    - "A request asks (or orders) the recipient to perform some activity". A question counts as a request.
    - A proposal or an amendment carries both a commitment and a request.
  - Inter-annotator kappa: Commit 0.72, Request 0.81.
  - Commit is the hardest act. Its F1 rose from 25.0 (baseline SVM) to 42.0 with engineered features.
  - "certain categories of messages can nonetheless be detected with high precision (above 80%) and reasonable recall (above 50%)", which "suggests that useful task-tracking tools could be constructed".
- **[Purver07]** M. Purver, J. Dowding, J. Niekrasz, P. Ehlen, S. Noorbaloochi, S. Peters. *Detecting and Summarizing Action Items in Multi-Party Dialogue*. SIGdial 2007, pp. 18–25. https://aclanthology.org/2007.sigdial-1.4 (PDF read).
  - Flat annotation of action-item utterances had agreement "as low as κ = 0.36".
  - They split action items into four roles: **D** task description, **T** timeframe, **O** owner, **A** agreement or commitment. Sub-classifiers for each role feed a super-classifier, and that structure improves detection over flat classification.
  - Per-utterance F-scores remained low (below 0.3). Task-description extraction reached F1 0.43 (baseline), with a 0.61 ceiling.
- **[Azarbonyad19]** H. Azarbonyad, R. Sim, R. W. White. *Domain Adaptation for Commitment Detection in Email*. WSDM 2019, pp. 672–680. https://doi.org/10.1145/3289600.3290984 (PDF read).
  - A commitment is "any sentence in an email where the sender is promising to do an action which can potentially be added to his/her TODO list or be worthy of a reminder". Detection is binary, per sentence.
  - The data are Enron (65,398 sentences, of which 3,337 are positive) and Avocado (13,021, of which 4,484 are positive). Sentences were crowd-labelled, with Krippendorff's α = 0.73.
  - The top cues are "i will", "i'll", "let you know", "call you", "i shall", "we will".
  - Logistic regression over word trigrams, in-domain: P 0.82, R 0.81 (Avocado); P 0.80, R 0.77 (Enron).
  - **Across corpora it degrades.** Training on Avocado and testing on Enron gives P 0.77, R 0.69, AUC 0.67. Domain adaptation recovers most of the loss (autoencoder: P 0.82, R 0.81).
  - Importance-sampling models "take about 4 minutes to train and several microseconds to test". The autoencoder needs about 50 ms per sample.
- **[SmartToDo20]** S. Mukherjee, S. Mukherjee, M. Hasegawa, A. H. Awadallah, R. White. *Smart To-Do: Automatic Generation of To-Do Items from Emails*. ACL 2020, pp. 8680–8689. arXiv:2005.06282v1, read in its HTML rendering, with figures spot-checked in the PDF.
  - The pipeline detects commitment sentences (P 86%, R 84%), selects helpful context from the same email and the previous one, then generates a to-do item with a copy mechanism so names and times survive. That reaches BLEU-4 0.23 and ROUGE-L 0.63, on par with humans.
  - Sender, recipients and subject matter. In 70.4% of replies, the earlier message held a helpful sentence.
  - Commitment labels: Cohen's κ 0.694.
  - No deadline extraction.

- **[Asthana24]** S. Asthana, S. Hilleli, P. He, A. Halfaker. *Summaries, Highlights, and Action Items: Design, Implementation and Evaluation of an LLM-powered Meeting Recap System*. CSCW 2024, arXiv:2307.15793v3.
  - Read in its HTML rendering. Only the first part was read verbatim; the findings below come from a summary of the rest and are unverified.
  - The system rewrites action items in the third person, with editable "assigned to" and "date" fields.
  - Seven users found trivial details extracted as tasks, and wrong pronouns and owners, more often for non-Western names.
  - Users preferred fixing a draft to starting from scratch. Additions and edits were reliable feedback; deletions were ambiguous.
  - Recording raised privacy objections.
- **[OSynth26]** I. Porada et al. (Otter.ai). *OSynth: A Longitudinal, Context-Sensitive Evaluation of Meeting Understanding*. arXiv:2610.29319v1, October 2026.
  - The realism check was read verbatim. Table 3 comes from a summary and is unverified.
  - Action-item assignee accuracy for a GPT stack: 0.485 from one meeting, 0.504 with prior-meeting outputs, 0.690 with full workspace context. The gain came mainly from knowing who is who (speaker enrollment, workspace text).

Golia & Kalita (arXiv 2312.17581) was seen only in search results and is not used.

## What the evidence says

1. **Commitments are detectable, imperfectly.** Humans agree at roughly κ 0.7. Good in-domain detectors reach about 0.8 precision and recall. Commit is harder than request.
2. **Structure beats flat labels.** Owner, task, time and agreement are separate signals [Purver07]. Who wrote the text matters [SmartToDo20]. Thread context helps [SmartToDo20], [Azarbonyad19 citing Lampert].
3. **Domain shift is the main failure.** A model trained on one organization's mail loses precision and recall on another's [Azarbonyad19]. Every user is a new domain.
4. **Cheap models suffice for a first pass.** Trigram logistic regression runs in microseconds and keys on a small set of phrases.
5. **Owner attribution is the weak point for LLMs.** Wrong owners and trivial "tasks" were the main complaints [Asthana24]. Knowing the people involved lifted assignee accuracy far more than prior-meeting history did [OSynth26] (unverified figures).
6. **Nothing reviewed verifies completion.** All the systems stop at detecting and reminding.

## Design implications for us

- **Representation.** A commitment has an owner (the user, someone else, or an agent session), a counterpart, a task, a due time, its source (app, thread, link and time), and a status: open, done, dropped, or snoozed.
- **Owners come from identity, not guessing.** We know which text the user typed and which account sent each message. "I" in the user's own outgoing text is the user. For others' text, the owner is resolved against the sender and recipients of the same thread before any model is asked.
- **Direction.**
  - Text the user typed (captured as typed or sent) gives the user's own commitments, the highest-value and most reliable class.
  - Text others sent gives requests made of the user.
  - Agent sessions give commitments the agent made ("I'll fix the tests next"), which ties into the switchboard.
- **Pipeline as a cascade.**
  1. A local lexical prefilter, tuned for recall, runs on redacted, already-captured text.
  2. Candidate sentences then go to a local classifier.
  3. Structured extraction of task and due time uses a model, local where possible, on candidates only.
  4. Nothing is surfaced without passing both stages.
- **Surfacing.** Commitments are not interruptions by default. A detected commitment is a *draft*: the user corrects it rather than writing it [Asthana24], and dismissals are treated as weak labels. They appear in the switchboard queue and the daily digest. The user accepts, edits or dismisses each one. Precision is favoured over recall, as [Cohen04] suggests.
- **Personal adaptation.** Accept and dismiss feedback is the user's own labelled data. It directly addresses domain shift [Azarbonyad19], and it is a layer 5 training signal that stays local.
- **Closing the loop (§8).** The timeline already observes sends, merges, uploads and calendar events. A commitment is marked done when its fulfilment is *observed*, for example the promised file attached in a reply to the same thread, or the PR merged. Otherwise it is offered as "did this happen?". This mirrors our rule that outcomes need observed evidence.

## Innovation candidates (§8)

| Candidate | Metric it targets | Evidence | Status |
| --- | --- | --- | --- |
| Conventional: an LLM reads every message or transcript and lists action items | — | Common in meeting-recap products (unverified) | Baseline. Costs a model call per document, and text leaves the device. |
| Cascade: lexical filter → local classifier → model on candidates only | model calls and bytes per 1k sentences, 10–100× | Commitment sentences are rare (5% of random Enron sentences [Azarbonyad19]), and the cues are lexical | Adopt first |
| Observed completion closes commitments automatically | false reminders, user effort | No reviewed system does this. We already capture the evidence. | Prototype after the timeline exists |
| Per-user adaptation from accept and dismiss feedback | precision and recall on the user's own text | Domain shift [Azarbonyad19] | After enough feedback accumulates |
| Deduplicating one commitment across chat, email, PR and meeting | duplicate reminders | None found | Later |

## Licensing

Enron is publicly released. Avocado is distributed by the LDC under a licence, so it must not be used for training or shipping without that licence (§5). The papers' code and models were not reviewed, and none is copied.

## Open

- Precision and recall on real developer text (chat, PR comments, agent transcripts) are unmeasured. This needs a labelled sample of the owner's own data, with consent.
- Due-time extraction quality. No reviewed paper measures it.
- How intrusive the surfacing feels. This needs user testing.
