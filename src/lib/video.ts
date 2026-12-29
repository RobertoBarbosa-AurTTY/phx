/** phx-web plays the YouTube links of an answer in place, so the agent may pick a lesson to watch. */
export const VIDEO_PROMPT = `The user studies in phx-web, which plays a YouTube link of your answer inside the chat.
When they ask to learn or understand a subject, search the web for the single best video on it (a focused lesson from a reliable source, in the user's language when a good one exists) and end the answer with its link alone on its own line, as [title](https://www.youtube.com/watch?v=ID), plus one line saying why that one.
Only give a video URL that a search returned in this conversation, never one from memory; without a search tool, give none.
No video for code changes, debugging or quick questions. Do not send them to browse YouTube.`;
