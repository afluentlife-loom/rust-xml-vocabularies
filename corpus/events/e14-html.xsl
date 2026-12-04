<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><html><head><title>t</title></head><body><xsl:for-each select='cat/*'><p class='{@id}'><xsl:value-of select='name'/><br/></p></xsl:for-each></body></html></xsl:template>
</xsl:stylesheet>
