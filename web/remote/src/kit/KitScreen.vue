<script setup lang="ts">
import { comeIn } from "#app/kit/comeIn.ts";
import KitBar from "#app/kit/KitBar.vue";
import { type Places, useKeptPlace } from "#app/kit/places.ts";
import { useScrolled } from "#app/kit/useScrolled.ts";
import { curve, isCalm } from "#app/kit/spring.ts";
import { kPage } from "konsta/vue";
import { onMounted, useTemplateRef } from "vue";

const FARTHEST_PX = 900;

const props = defineProps<{ title: string; name?: string; places?: Places }>();
const screen = useTemplateRef<HTMLElement>("screen");
const { scrolled, follow } = useScrolled();
const pageOf = () => screen.value?.querySelector(".kit-page");
const putBack = useKeptPlace({
  places: () => props.places,
  name: () => props.name,
  scroller: pageOf,
});

onMounted(putBack);

/** Goes to the top; the rows travel the way. */
function goToTop() {
  const page = pageOf();

  if (!page || page.scrollTop <= 4) {
    return;
  }

  const way = Math.min(page.scrollTop, FARTHEST_PX);
  page.scrollTop = 0;

  if (!isCalm()) {
    for (const part of page.children) {
      part.animate([{ transform: `translateY(${-way}px)` }, { transform: "translateY(0)" }], {
        ...curve(0.45, 1, 0),
        composite: "add",
      });
    }
  }
}

defineExpose({ comeIn: () => comeIn(pageOf()), goToTop });
</script>

<template>
  <div ref="screen" class="kit-screen kit-screen-tab">
    <kit-bar :scrolled="scrolled">
      <h1 class="kit-bar-names kit-bar-title">{{ title }}</h1>
      <slot name="state" />
    </kit-bar>
    <k-page class="kit-page" @scroll.passive="follow">
      <slot />
    </k-page>
  </div>
</template>
