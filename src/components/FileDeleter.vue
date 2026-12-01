<script setup lang="ts">
import { ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { FileLockInfo } from '../types';
import {
  FileX2,
  FolderOpen,
  Search,
  Trash2,
  ShieldAlert,
  Loader2,
  XCircle,
  CheckCircle2,
} from 'lucide-vue-next';

const filePath = ref('');
const lockers = ref<FileLockInfo[]>([]);
const hasQueried = ref(false);
const querying = ref(false);
const deleting = ref(false);
const forceDeleting = ref(false);
const killingPid = ref<number | null>(null);
const statusMsg = ref<{ type: 'success' | 'error' | 'info'; text: string } | null>(null);

function setStatus(type: 'success' | 'error' | 'info', text: string) {
  statusMsg.value = { type, text };
}

async function pickFile() {
  try {
    const selected = await open({ multiple: false, directory: false });
    if (typeof selected === 'string') {
      filePath.value = selected;
      lockers.value = [];
      hasQueried.value = false;
      statusMsg.value = null;
    }
  } catch (err) {
    console.error('Failed to open file picker:', err);
  }
}

async function queryLockers() {
  const path = filePath.value.trim();
  if (!path) {
    setStatus('error', '请先输入或选择要检查的文件路径');
    return;
  }

  querying.value = true;
  statusMsg.value = null;
  try {
    const result = await invoke<FileLockInfo[]>('find_file_lockers', { filePath: path });
    lockers.value = result;
    hasQueried.value = true;
    if (result.length === 0) {
      setStatus('success', '未查到占用进程，文件当前可以正常删除');
    } else {
      setStatus('info', `发现 ${result.length} 个进程正占用该文件`);
    }
  } catch (err: any) {
    setStatus('error', `查询失败: ${String(err)}`);
  } finally {
    querying.value = false;
  }
}

async function deleteFile() {
  const path = filePath.value.trim();
  if (!path) {
    setStatus('error', '请先输入或选择要删除的文件路径');
    return;
  }
  if (!confirm(`确定要删除文件吗？\n${path}\n此操作不可撤销。`)) {
    return;
  }

  deleting.value = true;
  statusMsg.value = null;
  try {
    await invoke('delete_file', { filePath: path });
    setStatus('success', '文件已成功删除');
    lockers.value = [];
    hasQueried.value = false;
  } catch (err: any) {
    setStatus('error', String(err));
    // Deletion failed, most likely because the file is locked — surface who's holding it.
    await queryLockers();
  } finally {
    deleting.value = false;
  }
}

async function forceDeleteFile() {
  const path = filePath.value.trim();
  if (!path) {
    setStatus('error', '请先输入或选择要删除的文件路径');
    return;
  }
  const names = lockers.value.map((l) => `${l.name} (PID: ${l.pid})`).join('\n');
  const confirmMsg = lockers.value.length
    ? `将强制关闭以下 ${lockers.value.length} 个进程并删除文件，此操作不可撤销：\n${names}`
    : `确定要强制关闭占用进程并删除文件吗？\n${path}`;
  if (!confirm(confirmMsg)) {
    return;
  }

  forceDeleting.value = true;
  statusMsg.value = null;
  try {
    const closed = await invoke<FileLockInfo[]>('force_delete_file', { filePath: path });
    const summary = closed.length
      ? `已关闭 ${closed.length} 个占用进程并删除文件`
      : '文件已成功删除';
    setStatus('success', summary);
    lockers.value = [];
    hasQueried.value = false;
  } catch (err: any) {
    setStatus('error', String(err));
  } finally {
    forceDeleting.value = false;
  }
}

async function killLocker(locker: FileLockInfo) {
  if (!confirm(`确定要强制关闭进程 "${locker.name}" (PID: ${locker.pid}) 吗？`)) {
    return;
  }
  killingPid.value = locker.pid;
  try {
    await invoke('kill_process', { pid: locker.pid });
    setStatus('success', `已关闭进程: ${locker.name} (PID: ${locker.pid})`);
    await queryLockers();
  } catch (err: any) {
    setStatus('error', `关闭进程失败: ${String(err)}`);
  } finally {
    killingPid.value = null;
  }
}
</script>

<template>
  <div class="h-full flex flex-col p-6 space-y-4 overflow-y-auto">
    <!-- Header -->
    <div class="pb-3 border-b border-slate-800">
      <h2 class="text-sm font-semibold text-white">文件删除</h2>
      <p class="text-xs text-slate-400 mt-1 leading-relaxed">
        选择或输入文件路径，查询当前占用该文件的进程，并支持直接删除或强制关闭占用进程后删除
      </p>
    </div>

    <!-- Path Input Row -->
    <div class="flex items-center space-x-2.5">
      <div class="relative flex-1">
        <FileX2 class="w-3.5 h-3.5 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
        <input
          v-model="filePath"
          type="text"
          placeholder="输入完整文件路径，例如 D:\\logs\\app.log"
          class="w-full pl-9 pr-3 py-2 bg-[#080d1a] border border-slate-700/80 rounded-xl text-xs text-white placeholder-slate-500 focus:outline-none focus:border-cyan-500 transition-colors font-mono"
          @keyup.enter="queryLockers"
        />
      </div>

      <button
        @click="pickFile"
        class="flex items-center space-x-1.5 px-3 py-2 rounded-xl bg-slate-800/80 hover:bg-slate-700 text-slate-300 border border-slate-700 text-xs font-medium transition-colors cursor-pointer shrink-0"
        title="浏览选择文件"
      >
        <FolderOpen class="w-3.5 h-3.5" />
        <span>浏览</span>
      </button>

      <button
        @click="queryLockers"
        :disabled="querying"
        class="flex items-center space-x-1.5 px-3 py-2 rounded-xl bg-cyan-500/10 hover:bg-cyan-500/20 text-cyan-300 border border-cyan-500/30 text-xs font-medium transition-colors cursor-pointer disabled:opacity-50 shrink-0"
        title="查询占用进程"
      >
        <Loader2 v-if="querying" class="w-3.5 h-3.5 animate-spin" />
        <Search v-else class="w-3.5 h-3.5" />
        <span>查询占用</span>
      </button>
    </div>

    <!-- Status Message -->
    <div
      v-if="statusMsg"
      class="px-4 py-2.5 rounded-xl text-xs flex items-center space-x-2 animate-fade-in"
      :class="{
        'bg-emerald-500/20 border border-emerald-500/40 text-emerald-300': statusMsg.type === 'success',
        'bg-rose-500/20 border border-rose-500/40 text-rose-300': statusMsg.type === 'error',
        'bg-amber-500/15 border border-amber-500/30 text-amber-300': statusMsg.type === 'info',
      }"
    >
      <CheckCircle2 v-if="statusMsg.type === 'success'" class="w-4 h-4 shrink-0" />
      <ShieldAlert v-else class="w-4 h-4 shrink-0" />
      <span>{{ statusMsg.text }}</span>
    </div>

    <!-- Lockers List -->
    <div
      v-if="hasQueried && lockers.length > 0"
      class="bg-[#0c1424]/60 border border-amber-900/40 rounded-2xl overflow-hidden"
    >
      <div class="px-4 py-2.5 bg-amber-950/20 border-b border-amber-900/40 text-[11px] font-semibold text-amber-300 uppercase tracking-wider">
        正在占用此文件的进程 ({{ lockers.length }})
      </div>
      <div class="divide-y divide-slate-800/50">
        <div
          v-for="locker in lockers"
          :key="locker.pid"
          class="flex items-center justify-between px-4 py-3 hover:bg-slate-800/25 transition-colors"
        >
          <div class="min-w-0 pr-4">
            <div class="flex items-center space-x-2">
              <span class="text-xs font-semibold text-slate-200">{{ locker.name }}</span>
              <span class="text-[10px] px-1.5 py-0.2 rounded bg-slate-800/90 text-slate-400 font-mono shrink-0">
                PID: {{ locker.pid }}
              </span>
            </div>
            <p v-if="locker.path" class="text-[10px] text-slate-500 truncate mt-0.5 font-mono select-all" :title="locker.path">
              {{ locker.path }}
            </p>
          </div>
          <button
            @click="killLocker(locker)"
            :disabled="killingPid === locker.pid"
            class="flex items-center space-x-1.5 px-2.5 py-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 text-rose-400 hover:text-rose-300 border border-rose-500/20 text-xs font-medium transition-all cursor-pointer disabled:opacity-50 shrink-0"
          >
            <XCircle class="w-3.5 h-3.5" :class="{ 'animate-spin': killingPid === locker.pid }" />
            <span>关闭进程</span>
          </button>
        </div>
      </div>
    </div>

    <!-- Action Buttons -->
    <div class="flex items-center space-x-3 pt-2">
      <button
        @click="deleteFile"
        :disabled="deleting || forceDeleting"
        class="flex items-center space-x-2 px-4 py-2.5 rounded-xl bg-rose-500/10 hover:bg-rose-500/20 text-rose-400 border border-rose-500/30 text-xs font-semibold transition-all cursor-pointer disabled:opacity-50"
      >
        <Loader2 v-if="deleting" class="w-4 h-4 animate-spin" />
        <Trash2 v-else class="w-4 h-4" />
        <span>删除文件</span>
      </button>

      <button
        v-if="hasQueried && lockers.length > 0"
        @click="forceDeleteFile"
        :disabled="deleting || forceDeleting"
        class="flex items-center space-x-2 px-4 py-2.5 rounded-xl bg-gradient-to-r from-amber-500 to-rose-600 hover:from-amber-400 hover:to-rose-500 text-white text-xs font-semibold transition-all cursor-pointer disabled:opacity-50 shadow-lg shadow-rose-500/20"
      >
        <Loader2 v-if="forceDeleting" class="w-4 h-4 animate-spin" />
        <ShieldAlert v-else class="w-4 h-4" />
        <span>强制关闭占用进程并删除</span>
      </button>
    </div>
  </div>
</template>
