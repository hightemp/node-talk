package org.nodetalk.android

import androidx.core.content.FileProvider

/** Own provider class so it does not clash with the app's FileProvider. */
class NodeTalkFileProvider : FileProvider()
