<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><out xmlns='urn:out' xmlns:q='urn:q'><xsl:apply-templates select='cat/*'/></out></xsl:template>
<xsl:template match='item | x:item'><rec id='{@id}' q:n='{local-name()}' xmlns:q='urn:q'><xsl:value-of select='name'/></rec><bare xmlns=''/></xsl:template>
</xsl:stylesheet>
