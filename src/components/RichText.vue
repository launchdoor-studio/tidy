<script setup lang="ts">
import { Bold, Heading2, Italic, Link as LinkIcon, List, ListOrdered, Code } from '@lucide/vue'
import Placeholder from '@tiptap/extension-placeholder'
import { Markdown } from '@tiptap/markdown'
import StarterKit from '@tiptap/starter-kit'
import { EditorContent, useEditor } from '@tiptap/vue-3'
import { ref, watch } from 'vue'
import { api } from '../lib/api'
import { attempt } from '../lib/state'

const p = defineProps<{ modelValue: string; editable?: boolean; placeholder?: string }>()
const emit = defineEmits<{ 'update:modelValue': [string] }>()
const linking = ref<string | null>(null)

const editor = useEditor({
  editable: p.editable ?? false,
  content: p.modelValue,
  contentType: 'markdown',
  // Markdown has no underline, so offering it would lose formatting on save.
  extensions: [StarterKit.configure({ underline: false, link: { openOnClick: false, protocols: ['mailto'] } }), Placeholder.configure({ placeholder: p.placeholder ?? '' }), Markdown],
  editorProps: { attributes: { class: 'text', 'aria-label': 'Notes' } },
  onUpdate: ({ editor }) => emit('update:modelValue', editor.isEmpty ? '' : editor.getMarkdown()),
})
watch(() => p.modelValue, (v) => {
  const e = editor.value
  if (e && !e.isFocused && v !== e.getMarkdown()) e.commands.setContent(v, { contentType: 'markdown', emitUpdate: false })
})

function click(e: MouseEvent) {
  const a = (e.target as Element).closest('a')
  if (!a) return
  e.preventDefault()
  if (!p.editable) void attempt(() => api('open_link', { url: a.href }))
}
function setLink() {
  const url = linking.value?.trim()
  const c = editor.value!.chain().focus().extendMarkRange('link')
  if (url) c.setLink({ href: /^[a-z]+:/i.test(url) ? url : `https://${url}` }).run()
  else c.unsetLink().run()
  linking.value = null
}
const tools = [
  { name: 'bold', label: 'Bold', icon: Bold, run: () => editor.value!.chain().focus().toggleBold().run() },
  { name: 'italic', label: 'Italic', icon: Italic, run: () => editor.value!.chain().focus().toggleItalic().run() },
  { name: 'heading', label: 'Heading', icon: Heading2, run: () => editor.value!.chain().focus().toggleHeading({ level: 2 }).run() },
  { name: 'bulletList', label: 'Bulleted list', icon: List, run: () => editor.value!.chain().focus().toggleBulletList().run() },
  { name: 'orderedList', label: 'Numbered list', icon: ListOrdered, run: () => editor.value!.chain().focus().toggleOrderedList().run() },
  { name: 'code', label: 'Code', icon: Code, run: () => editor.value!.chain().focus().toggleCode().run() },
  { name: 'link', label: 'Link', icon: LinkIcon, run: () => { linking.value = editor.value!.getAttributes('link').href ?? '' } },
]
</script>

<template>
  <div class="rich" :class="{ editable }" @click="click">
    <div v-if="editable && editor" class="tools">
      <template v-if="linking === null">
        <button v-for="t in tools" :key="t.name" type="button" class="icon" :class="{ on: editor.isActive(t.name) }" :aria-label="t.label" :aria-pressed="editor.isActive(t.name)" :title="t.label" @click="t.run"><component :is="t.icon" /></button>
      </template>
      <input v-else v-model="linking" class="field" placeholder="https://" aria-label="Link address" autofocus @keydown.enter.prevent="setLink" @keydown.esc.stop.prevent="linking = null" @blur="setLink" />
    </div>
    <EditorContent :editor="editor" />
  </div>
</template>

<style scoped>
.editable { border-radius: 9px; background: var(--sunk); box-shadow: inset 0 0 0 1px var(--line); }
.editable:focus-within { box-shadow: inset 0 0 0 1.75px var(--mint-ink); }
.tools { display: flex; gap: 1px; padding: 4px 4px 0; height: 36px; }
.tools .icon { width: 28px; height: 28px; }
.tools .field { height: 28px; }
.rich :deep(.tiptap) { line-height: 1.5; overflow-wrap: anywhere; }
.rich :deep(.tiptap:focus) { outline: none; }
.editable :deep(.tiptap) { padding: 4px 11px 10px; min-height: 84px; max-height: 240px; overflow: auto; }
.rich :deep(p) { margin: 0 0 8px; }
.rich :deep(p:last-child) { margin-bottom: 0; }
.rich :deep(h1), .rich :deep(h2), .rich :deep(h3) { font-weight: 640; font-size: 15px; margin: 10px 0 4px; }
.rich :deep(ul), .rich :deep(ol) { margin: 0 0 8px; padding-left: 20px; }
.rich :deep(li p) { margin: 0; }
.rich :deep(a) { color: var(--mint-ink); text-underline-offset: 2px; cursor: pointer; }
.rich :deep(code) { font: 12.5px ui-monospace, Menlo, monospace; background: var(--hover); padding: 1px 4px; border-radius: 4px; }
.rich :deep(blockquote) { margin: 0 0 8px; padding-left: 12px; border-left: 2px solid var(--line); color: var(--soft); }
.rich :deep(.is-editor-empty:first-child::before) { content: attr(data-placeholder); color: color-mix(in srgb, var(--soft) 75%, transparent); float: left; height: 0; pointer-events: none; }
</style>
