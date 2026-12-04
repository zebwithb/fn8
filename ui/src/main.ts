import { mount } from "svelte";

import "./styles/tokens.css";
import "./styles/components.css";
import "./styles/app.css";
import App from "./App.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("index.html has no #app element");

export default mount(App, { target });
