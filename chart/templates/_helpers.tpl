{{/* Common name + label helpers. */}}

{{- define "wireguard-node.name" -}}
{{- .Chart.Name -}}
{{- end -}}

{{- define "wireguard-node.labels" -}}
app.kubernetes.io/name: {{ include "wireguard-node.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" }}
{{- end -}}

{{/* Full image ref. Defaults the tag to .Chart.AppVersion when unset in values. */}}
{{- define "wireguard-node.image" -}}
{{- $tag := default .Chart.AppVersion .Values.image.tag -}}
{{- printf "%s:%s" .Values.image.repository $tag -}}
{{- end -}}

{{/* Path the coredns sidecar reads its Corefile from. */}}
{{- define "wireguard-node.corefilePath" -}}
/etc/coredns/Corefile
{{- end -}}
