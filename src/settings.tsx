import type { Translate } from "./locale";
import { useState } from "react";
const defaults = {
  threads: 4,
  width: 42,
  cps: 17,
  seconds: 6,
  vtt: false,
  txt: false,
  embed: false,
  words: "",
};
export type Options = typeof defaults;
export function load(): Options {
  return {
    ...defaults,
    ...JSON.parse(localStorage.getItem("settings") ?? "{}"),
  };
}
export function serialize({ words, ...options }: Options) {
  const dictionary = Object.fromEntries(
    words
      .split("\n")
      .filter((line) => line.trim())
      .map((line) => {
        const pair = line.split("=").map((part) => part.trim());
        if (pair.length !== 2 || pair.some((word) => !word || /\s/.test(word)))
          throw Error("Enter one word pair per line like github = GitHub");
        return [pair[0].toLowerCase(), pair[1]];
      }),
  );
  return { ...options, dictionary };
}
const fields = [
  ["width", "Characters per line", 12, 80],
  ["seconds", "Maximum seconds per cue", 1, 12],
  ["cps", "Target characters per second", 5, 40],
  ["threads", "CPU threads", 1, 32],
] as const;
export function Preferences({
  t,
  value,
  save,
}: {
  t: Translate;
  value: Options;
  save: (o: Options) => void;
}) {
  const [draft, set] = useState(value);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        save(draft);
      }}
    >
      <h2>{t("Output")}</h2>
      <p>
        {t(
          "English SRT files are saved next to each video. Existing files are kept.",
        )}
      </p>
      {(
        [
          ["vtt", "Also save WebVTT (.vtt)"],
          ["txt", "Also save plain text (.txt)"],
          ["embed", "Create a separate video with selectable subtitles"],
        ] as const
      ).map(([key, label]) => (
        <label key={key}>
          <input
            type="checkbox"
            checked={draft[key]}
            onChange={(e) => set({ ...draft, [key]: e.target.checked })}
          />
          {t(label)}
        </label>
      ))}
      <h2>{t("Timing & performance")}</h2>
      <div className="fields">
        {fields.map(([key, label, min, max]) => (
          <label key={key}>
            {t(label)}
            <input
              type="number"
              required
              min={min}
              max={max}
              value={Number.isNaN(draft[key]) ? "" : draft[key]}
              onChange={(e) => set({ ...draft, [key]: e.target.valueAsNumber })}
            />
          </label>
        ))}
      </div>
      <h2>{t("Custom dictionary")}</h2>
      <p>
        {t(
          "One correction per line. Use single words and keep the desired capitalization.",
        )}
      </p>
      <textarea
        dir="ltr"
        aria-label={t("Word corrections")}
        placeholder={"github = GitHub\njavascript = JavaScript"}
        value={draft.words}
        onChange={(e) => set({ ...draft, words: e.target.value })}
      />
      <button className="primary">{t("Save settings")}</button>
    </form>
  );
}
