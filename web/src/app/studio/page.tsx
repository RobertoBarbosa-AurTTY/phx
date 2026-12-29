import type { Metadata } from "next";
import { Suspense } from "react";
import { M3 } from "@/components/studio/m3";
import { ProjectDesign } from "@/components/studio/project-design";

export const metadata: Metadata = { title: "studio · Phoenix A" };

/** ?app: the screens of the project in use, instead of the studio's own projects. */
async function Studio({ searchParams }: Pick<PageProps<"/studio">, "searchParams">) {
  return "app" in (await searchParams) ? <ProjectDesign /> : <M3 />;
}

export default function StudioPage({ searchParams }: PageProps<"/studio">) {
  return (
    <Suspense>
      <Studio searchParams={searchParams} />
    </Suspense>
  );
}
