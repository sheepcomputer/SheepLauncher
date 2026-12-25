// Bundle only the upstream libraries. The editor itself stays readable.
import * as shaders from "@paper-design/shaders-react";
import { createElement, Suspense } from "react";
import { createRoot } from "react-dom/client";

window.paper = { shaders, createElement, createRoot, Suspense };
