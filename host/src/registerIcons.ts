import { addCollection } from "@iconify/vue";
import type { IconifyJSON } from "@iconify/types";
import subset from "./assets/mdi-subset.json";

/* Bundle only the icons we use — full MDI is ~3 MB. */
addCollection(subset as IconifyJSON);
