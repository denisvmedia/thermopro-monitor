# Set up your home with AI

The quickest way to get your flat onto the page is to let an AI assistant
write the config file. A chat assistant such as ChatGPT or Claude can turn
a picture or a description of your floor plan into the file. A coding agent
such as Claude Code, running on the machine with thermopro-monitor, can
also find your sensors, ask you where they are, and check the file.

Each folder holds a prompt that was tested, what it was given, and what came
back:

| Folder | Use it when | Works in |
|---|---|---|
| [floor-plan-picture](floor-plan-picture/) | You have a picture of the floor plan: from the listing, a photo of a paper plan, a screenshot. | Any chat that takes images |
| [description](description/) | You have no picture, but you can describe the rooms and their sizes. | Any chat |
| [change-config](change-config/) | You already have a config and want to add a sensor, rename or split a room, or add an air conditioner. | Any chat |
| [agent](agent/) | An agent can run commands on the machine with thermopro-monitor. It finds the sensors itself. | A coding agent with a shell |

In each folder:

- `prompt.md`: the prompt. Copy it, and change the parts about your home:
  the sensors and their rooms, the air conditioners, the title. Keep the
  format and rules at the end: the assistant knows nothing about this
  program, and the program rejects fields it does not know.
- the input, where there is one, such as `floor-plan.png`;
- `result.json`: the answer we got, unchanged;
- `result.png`: how the page shows that answer.
- for the agent, `conversation.md`: what it asked and what it was told.

## After the answer

1. Save the answer as your config file and restart the service. If the
   file is wrong, the service stops at once and says what is wrong: paste
   that message back into the chat and ask for a fix.
2. Open the page and press **Edit layout** to adjust what the assistant got
   slightly off: drag a corner, a sensor or an air conditioner, then press
   **Copy config** and save the file again. See
   [docs/floor-plan.md](../docs/floor-plan.md).

## How they were tested

Each prompt was given to a fresh assistant with no other context, and each
answer was checked by starting thermopro-monitor with it and looking at the
page. The chat prompts were also given to agents told to list everything
they had to guess, and the prompts were fixed until nothing important was
left to guess.

Tested with Claude (Opus 5.5) on 2026-12-09.
