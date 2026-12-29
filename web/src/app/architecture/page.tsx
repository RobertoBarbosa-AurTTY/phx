import type { Metadata } from "next";
import { ArchitecturePage } from "@/components/architecture/architecture";

export const metadata: Metadata = { title: "architecture · Phoenix A" };

export default function Page() {
  return <ArchitecturePage />;
}
