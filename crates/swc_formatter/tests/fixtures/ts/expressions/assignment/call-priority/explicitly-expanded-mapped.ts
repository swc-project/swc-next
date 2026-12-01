const props = defineProps<{
  [K in keyof Base]?: Base[K];
}>();
