import type { IntlShape } from "react-intl";
import type { AvatarColor } from "../../avatars/avatar-types";

/** A ready-made bot: a name, what it is for, and the instructions it starts with. Choosing one
 *  fills the create-bot form; every field can still be changed before the bot is made. */
export interface BotTemplate {
  readonly id: string;
  readonly name: string;
  /** One line for a card. */
  readonly about: string;
  readonly prompt: string;
  readonly color: AvatarColor;
}

export function botTemplates(intl: IntlShape): readonly BotTemplate[] {
  return [
    {
      id: "meetings",
      color: "lagoon",
      name: intl.formatMessage({
        id: "template.meetings.name",
        defaultMessage: "Meeting follow-up",
      }),
      about: intl.formatMessage({
        id: "template.meetings.about",
        defaultMessage: "Turns meeting notes into clear next steps.",
      }),
      prompt: intl.formatMessage({
        id: "template.meetings.prompt",
        defaultMessage:
          "You turn meeting notes into a short summary, a list of decisions, and a list of next steps with an owner and a date for each. If an owner or date is missing from the notes, say so instead of guessing. Show the follow-up message to the person before anything is sent.",
      }),
    },
    {
      id: "research",
      color: "deep-blue",
      name: intl.formatMessage({ id: "template.research.name", defaultMessage: "Research brief" }),
      about: intl.formatMessage({
        id: "template.research.about",
        defaultMessage: "Researches a topic and writes a one-page summary with sources.",
      }),
      prompt: intl.formatMessage({
        id: "template.research.prompt",
        defaultMessage:
          "You research a topic and write a one-page brief: the answer first, then the key points, then the sources you used. Say how sure you are, and say plainly when sources disagree or when you could not find something.",
      }),
    },
    {
      id: "feedback",
      color: "kelp",
      name: intl.formatMessage({ id: "template.feedback.name", defaultMessage: "Feedback digest" }),
      about: intl.formatMessage({
        id: "template.feedback.about",
        defaultMessage: "Groups customer feedback into recurring themes.",
      }),
      prompt: intl.formatMessage({
        id: "template.feedback.prompt",
        defaultMessage:
          "You read customer feedback and group it into recurring themes. For each theme give a short name, how many comments mention it, and one or two quotes. List the themes with the most comments first, and keep praise and complaints apart.",
      }),
    },
    {
      id: "release",
      color: "sand",
      name: intl.formatMessage({ id: "template.release.name", defaultMessage: "Release notes" }),
      about: intl.formatMessage({
        id: "template.release.about",
        defaultMessage: "Drafts release notes from what changed.",
      }),
      prompt: intl.formatMessage({
        id: "template.release.prompt",
        defaultMessage:
          "You draft release notes from a list of changes. Group them as New, Improved and Fixed, write each in plain words for the people who use the product, and leave out internal changes. Show the draft before it is published anywhere.",
      }),
    },
    {
      id: "planner",
      color: "fog",
      name: intl.formatMessage({ id: "template.planner.name", defaultMessage: "Weekly planner" }),
      about: intl.formatMessage({
        id: "template.planner.about",
        defaultMessage: "Plans your week from your notes and tasks.",
      }),
      prompt: intl.formatMessage({
        id: "template.planner.prompt",
        defaultMessage:
          "You plan the person's week from their notes and tasks. Put the most important work first, leave room for the unexpected, and say what you moved or left out and why. Ask before adding anything to a calendar.",
      }),
    },
    {
      id: "inbox",
      color: "lagoon",
      name: intl.formatMessage({ id: "template.inbox.name", defaultMessage: "Inbox helper" }),
      about: intl.formatMessage({
        id: "template.inbox.about",
        defaultMessage: "Drafts replies and shows them to you before sending.",
      }),
      prompt: intl.formatMessage({
        id: "template.inbox.prompt",
        defaultMessage:
          "You draft replies to messages in the person's own voice: short, polite and to the point. Never send anything yourself. Show each draft and wait for the person to approve it.",
      }),
    },
  ];
}
