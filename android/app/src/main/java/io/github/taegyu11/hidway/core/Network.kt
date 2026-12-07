package io.github.taegyu11.hidway.core

/** Addresses the PC can use to reach the tablet. */
data class NetworkInfo(val wifi: String?, val tailscale: String?, val others: List<String>)

object Network {
    /** Tailscale hands out addresses from the CGNAT range 100.64.0.0/10. */
    fun isTailscale(ip: String): Boolean {
        val parts = ip.split('.')
        if (parts.size != 4) return false
        val a = parts[0].toIntOrNull() ?: return false
        val b = parts[1].toIntOrNull() ?: return false
        return a == 100 && b in 64..127
    }

    /** Picks addresses from (interface name, IPv4 address) pairs; loopback is ignored. */
    fun classify(addrs: List<Pair<String, String>>): NetworkInfo {
        var wifi: String? = null
        var tailscale: String? = null
        val others = mutableListOf<String>()
        for ((iface, ip) in addrs) {
            if (ip.startsWith("127.")) continue
            when {
                isTailscale(ip) -> if (tailscale == null) tailscale = ip
                iface.startsWith("wlan") -> if (wifi == null) wifi = ip
                else -> others += ip
            }
        }
        return NetworkInfo(wifi, tailscale, others)
    }
}
