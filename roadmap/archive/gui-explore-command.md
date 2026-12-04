+++
id = "gui-explore-command"
title = "GUI frontend for the explore command"
filed = 2026-12-04
closed = 2026-12-04
outcome = "declined"
+++

[cli-explore-command](../items/cli-explore-command.md) adds an `explore` workflow: it takes a fuzzy problem, reads the code, `done.md` and `decisions.md`, and comes back with pitches for items, with their dependencies and suggested buckets. It lives where an agent runs it, in the skill. The GUI, where the roadmap is read as a whole, has no way into it, so someone looking at the queue who spots a gap has to switch to an agent and describe the context again.

What is unsettled is how the GUI reaches a workflow that an agent runs. The 2026-11-12 decision, which the 2026-11-23 one keeps, has the GUI read and write only through the CLI as a subprocess, keep no state outside `roadmap/`, and never commit. Explore isn't a CLI command, and its pitches need a person to say yes before anything is filed. So a frontend probably starts the conversation, for example by handing an agent a prompt that names the problem and the items in view, and shows nothing it hasn't read back from the files. That shape is for this item's design to decide, after cli-explore-command settles what explore takes and returns.

Done when the GUI can start an explore from the queue or an item page, with what is in view as its context. Pitches still reach the roadmap only through a person's yes and the CLI, and the GUI shows them once they are filed.

**2026-12-04: declined.** Both making new items and exploring the problem requires the AI and we dont have a connection to claude yet in this app
