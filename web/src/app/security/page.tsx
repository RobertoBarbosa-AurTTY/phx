import type { Metadata } from "next";
import { SecurityPage } from "@/components/security/security";

export const metadata: Metadata = { title: "security · Phoenix A" };

export default function Page() {
  return <SecurityPage />;
}
