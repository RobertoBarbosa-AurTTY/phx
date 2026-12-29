import type { Metadata } from "next";
import { connection } from "next/server";
import { Suspense } from "react";
import { LearningPanel } from "@/components/learning/panel";
import { Library } from "@/components/library/library";
import { Views } from "@/components/library/views";
import { PageFrame } from "@/components/page-frame";
import { readFocus } from "@/lib/read-focus";
import type { Book } from "@/lib/library";
import { listBooks } from "@/lib/read-library";
import { readNotes } from "@/lib/read-schedule";
import { localDate, parsePlan, studyLog } from "@/lib/schedule";

export const metadata: Metadata = { title: "learning · Phoenix A" };

async function readPlan() {
  try {
    return parsePlan(await readNotes());
  } catch (error) {
    console.error("study notes:", error);
  }
}

async function Panel() {
  await connection(); // the notes change at every lesson: read them on each visit
  const plan = await readPlan();
  if (!plan)
    return (
      <p role="alert" className="m-auto text-red">
        Não consegui ler as notas de estudo.
      </p>
    );
  const today = localDate();
  return <LearningPanel focus={await readFocus(today, studyLog(plan, today))} plan={plan} today={today} />;
}

async function Books() {
  await connection(); // a book may have been indexed since the last visit
  let books: Book[] = [];
  try {
    books = await listBooks();
  } catch (error) {
    console.error("library:", error);
  }
  return <Library books={books} />;
}

export default function LearningPage() {
  return (
    <PageFrame current="/learning">
      <Suspense>
        <Views
          study={
            <Suspense
              fallback={
                <p role="status" className="m-auto text-dim">
                  abrindo o seu estudo…
                </p>
              }
            >
              <Panel />
            </Suspense>
          }
          library={
            <Suspense
              fallback={
                <p role="status" className="m-auto text-dim">
                  abrindo a biblioteca…
                </p>
              }
            >
              <Books />
            </Suspense>
          }
        />
      </Suspense>
    </PageFrame>
  );
}
