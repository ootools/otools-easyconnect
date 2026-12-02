<script setup lang="ts">
const props=defineProps<{status:string}>();
const labels:Record<string,string>={connected:'已连接',connecting:'连接中',authenticating:'验证中','needs-input':'待输入验证码',reconnecting:'重连中',disconnected:'未连接',error:'连接异常'};
</script>
<template><span class="status-pill" :class="`status-${props.status}`"><i></i>{{labels[props.status]||props.status}}</span></template>
