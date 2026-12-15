"""A chat: one Claude Code session per browser chat, run as study mode.

  options        how the agent's process is set up
  session        one chat: ask() streams an answer's events
  sessions       the chats open now
  conversations  the conversations saved on disk, and whether one can be continued
  sources        the index a chat may see; an answer's Sources linked to the passages
  links          labels for the lookups shown, and the links in an answer
  saved          a saved conversation shown as the chat showed it
  summarize      the Terse version of an answer
  usage          what context the agent was sent and what it used
  search         searching the reader's saved conversations
  forget         deleting a conversation everywhere it is kept
"""
